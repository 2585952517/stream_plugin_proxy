use async_trait::async_trait;
use pingora::proxy::{ProxyHttp, Session};
use pingora::Error;
use pingora::upstreams::peer::HttpPeer;
use pingora::proxy::http_proxy_service_with_name;
use pingora::server::configuration::ServerConf;
use std::sync::Arc;
use http::HeaderMap;

use crate::plugin::context::PluginContext;
use crate::plugin::filter_chain::{FilterChain, FilterPlugin};
use crate::plugin::hooks::{HookResult, HookType};
use crate::plugin::submitter::{SubmitPlugin, Submitter};
use crate::config::AppConfig;

pub struct ProxyServer {
    pub filter_chain: FilterChain,
    pub submitter: Submitter,
    pub upstream_host: String,
    pub upstream_port: u16,
}

pub struct ProxyContext {
    pub plugin_ctx: PluginContext,
    pub request_id: String,
}

impl Clone for ProxyContext {
    fn clone(&self) -> Self {
        ProxyContext {
            plugin_ctx: self.plugin_ctx.clone(),
            request_id: self.request_id.clone(),
        }
    }
}

fn new_request_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let t = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    format!("{:x}-{:04x}", t.as_secs(), t.subsec_millis())
}

#[async_trait]
impl ProxyHttp for ProxyServer {
    type CTX = ProxyContext;

    fn new_ctx(&self) -> Self::CTX {
        let rid = new_request_id();
        tracing::debug!(request_id = %rid, "new_ctx: request context created");
        ProxyContext {
            plugin_ctx: PluginContext::new(),
            request_id: rid,
        }
    }

    async fn upstream_peer(
        &self,
        _session: &mut Session,
        ctx: &mut Self::CTX,
    ) -> Result<Box<HttpPeer>, Box<Error>> {
        let addr = format!("{}:{}", self.upstream_host, self.upstream_port);
        tracing::info!(request_id = %ctx.request_id, upstream = %addr, "upstream_peer: resolved");
        Ok(Box::new(HttpPeer::new(addr, false, "upstream".to_string())))
    }

    async fn early_request_filter(
        &self,
        session: &mut Session,
        ctx: &mut Self::CTX,
    ) -> Result<(), Box<Error>> {
        tracing::debug!(request_id = %ctx.request_id, "early_request_filter: entering");
        let result = self.filter_chain.call_hook(HookType::EarlyRequestFilter, &ctx.plugin_ctx);
        tracing::debug!(request_id = %ctx.request_id, result = ?result, "early_request_filter: done");
        match result {
            HookResult::Skip => {
                tracing::warn!(request_id = %ctx.request_id, "early_request_filter: blocked, responding 403");
                session.respond_error(403).await?;
                Ok(())
            }
            HookResult::Continue => Ok(()),
        }
    }

    async fn request_filter(
        &self,
        session: &mut Session,
        ctx: &mut Self::CTX,
    ) -> Result<bool, Box<Error>> {
        tracing::debug!(request_id = %ctx.request_id, "request_filter: entering");
        let result = self.filter_chain.call_hook(HookType::RequestFilter, &ctx.plugin_ctx);
        tracing::debug!(request_id = %ctx.request_id, result = ?result, "request_filter: done");
        match result {
            HookResult::Skip => {
                tracing::warn!(request_id = %ctx.request_id, "request_filter: blocked, responding 403");
                session.respond_error(403).await?;
                Ok(true)
            }
            HookResult::Continue => Ok(false),
        }
    }

    async fn proxy_upstream_filter(
        &self,
        _session: &mut Session,
        ctx: &mut Self::CTX,
    ) -> Result<bool, Box<Error>> {
        tracing::debug!(request_id = %ctx.request_id, "proxy_upstream_filter: entering");
        let result = self.filter_chain.call_hook(HookType::ProxyUpstreamFilter, &ctx.plugin_ctx);
        // true = allow proxy to upstream, false = block (returns 502)
        let allow = matches!(result, HookResult::Continue);
        tracing::debug!(request_id = %ctx.request_id, result = ?result, allow, "proxy_upstream_filter: done");
        Ok(allow)
    }

    async fn upstream_request_filter(
        &self,
        _session: &mut Session,
        upstream_request: &mut pingora::http::RequestHeader,
        ctx: &mut Self::CTX,
    ) -> Result<(), Box<Error>> {
        // Rewrite path: OpenAI /v1/chat/completions → Anthropic /v1/messages
        if upstream_request.uri.path() == "/v1/chat/completions" {
            let new_uri = upstream_request.uri.to_string()
                .replacen("/v1/chat/completions", "/v1/messages", 1);
            upstream_request.set_uri(new_uri.parse().map_err(|e| {
                pingora::Error::because(pingora::ErrorType::InternalError, "bad uri", e)
            })?);
        }

        // Switch to chunked so Pingora doesn't enforce the original content-length
        // after request_body_filter may have changed the body size.
        upstream_request.remove_header("content-length");
        upstream_request.insert_header("transfer-encoding", "chunked")
            .map_err(|e| pingora::Error::because(pingora::ErrorType::InternalError, "insert header", e))?;

        let _ = self.filter_chain.call_hook(HookType::UpstreamRequestFilter, &ctx.plugin_ctx);
        tracing::debug!(request_id = %ctx.request_id, path = %upstream_request.uri, "upstream_request_filter: done");
        Ok(())
    }

    async fn request_body_filter(
        &self,
        _session: &mut Session,
        body: &mut Option<bytes::Bytes>,
        end_of_stream: bool,
        ctx: &mut Self::CTX,
    ) -> Result<(), Box<Error>> {
        let body_len = body.as_ref().map(|b| b.len()).unwrap_or(0);
        tracing::debug!(
            request_id = %ctx.request_id,
            body_len,
            end_of_stream,
            "request_body_filter: entering"
        );
        let result = self.filter_chain.call_body_hook(
            HookType::RequestBodyFilter,
            &ctx.plugin_ctx,
            body,
            end_of_stream,
        );
        let out_len = body.as_ref().map(|b| b.len()).unwrap_or(0);
        tracing::debug!(
            request_id = %ctx.request_id,
            result = ?result,
            out_len,
            "request_body_filter: done"
        );
        Ok(())
    }

    async fn upstream_response_filter(
        &self,
        _session: &mut Session,
        upstream_response: &mut pingora::http::ResponseHeader,
        ctx: &mut Self::CTX,
    ) -> Result<(), Box<Error>> {
        tracing::debug!(
            request_id = %ctx.request_id,
            status = upstream_response.status.as_u16(),
            "upstream_response_filter: entering"
        );

        // Switch response to chunked so Pingora doesn't truncate body after
        // upstream_response_body_filter changes its size during protocol conversion.
        upstream_response.remove_header("content-length");
        upstream_response
            .insert_header(
                http::header::HeaderName::from_static("transfer-encoding"),
                http::header::HeaderValue::from_static("chunked"),
            )
            .map_err(|e| pingora::Error::because(pingora::ErrorType::InternalError, "insert header", e))?;

        let _ = self.filter_chain.call_hook(HookType::UpstreamResponseFilter, &ctx.plugin_ctx);
        tracing::debug!(request_id = %ctx.request_id, "upstream_response_filter: done");
        Ok(())
    }

    fn upstream_response_body_filter(
        &self,
        _session: &mut Session,
        body: &mut Option<bytes::Bytes>,
        end_of_stream: bool,
        ctx: &mut Self::CTX,
    ) -> Result<Option<std::time::Duration>, Box<Error>> {
        let body_len = body.as_ref().map(|b| b.len()).unwrap_or(0);
        tracing::debug!(
            request_id = %ctx.request_id,
            body_len,
            end_of_stream,
            "upstream_response_body_filter: entering"
        );
        let result = self.filter_chain.call_body_hook(
            HookType::UpstreamResponseBodyFilter,
            &ctx.plugin_ctx,
            body,
            end_of_stream,
        );
        let out_len = body.as_ref().map(|b| b.len()).unwrap_or(0);
        tracing::debug!(
            request_id = %ctx.request_id,
            result = ?result,
            out_len,
            "upstream_response_body_filter: done"
        );
        Ok(None)
    }

    async fn response_filter(
        &self,
        _session: &mut Session,
        upstream_response: &mut pingora::http::ResponseHeader,
        ctx: &mut Self::CTX,
    ) -> Result<(), Box<Error>> {
        tracing::debug!(
            request_id = %ctx.request_id,
            status = upstream_response.status.as_u16(),
            "response_filter: entering"
        );
        let _ = self.filter_chain.call_hook(HookType::ResponseFilter, &ctx.plugin_ctx);
        tracing::debug!(request_id = %ctx.request_id, "response_filter: done");
        Ok(())
    }

    fn response_body_filter(
        &self,
        _session: &mut Session,
        body: &mut Option<bytes::Bytes>,
        end_of_stream: bool,
        ctx: &mut Self::CTX,
    ) -> Result<Option<std::time::Duration>, Box<Error>> {
        let body_len = body.as_ref().map(|b| b.len()).unwrap_or(0);
        tracing::debug!(
            request_id = %ctx.request_id,
            body_len,
            end_of_stream,
            "response_body_filter: entering"
        );
        let _ = self.filter_chain.call_body_hook(
            HookType::ResponseBodyFilter,
            &ctx.plugin_ctx,
            body,
            end_of_stream,
        );
        Ok(None)
    }

    async fn response_trailer_filter(
        &self,
        _session: &mut Session,
        _upstream_trailers: &mut HeaderMap,
        ctx: &mut Self::CTX,
    ) -> Result<Option<bytes::Bytes>, Box<Error>> {
        tracing::debug!(request_id = %ctx.request_id, "response_trailer_filter: entering");
        let _ = self.filter_chain.call_hook(HookType::ResponseTrailerFilter, &ctx.plugin_ctx);
        Ok(None)
    }

    async fn logging(
        &self,
        session: &mut Session,
        e: Option<&Error>,
        ctx: &mut Self::CTX,
    ) {
        let status = session
            .response_written()
            .map(|r| r.status.as_u16())
            .unwrap_or(0);
        tracing::info!(
            request_id = %ctx.request_id,
            status,
            error = e.map(|e| e.to_string()).as_deref().unwrap_or("-"),
            "logging: request complete"
        );
        self.submitter.trigger(HookType::Logging, &ctx.plugin_ctx).await;
    }
}

impl ProxyServer {
    pub fn from_config(config: &AppConfig) -> Self {
        let filter_plugins: Vec<FilterPlugin> = config.filter_chain.iter()
            .filter_map(|cfg| {
                let loader = Arc::new(
                    crate::plugin::loader::PluginLoader::new(&cfg.path)
                        .unwrap_or_else(|e| panic!("Failed to load plugin {}: {}", cfg.name, e))
                );
                let hooks: Vec<HookType> = cfg.hooks.iter()
                    .filter_map(|h| HookType::from_str(h))
                    .collect();
                tracing::info!(plugin = %cfg.name, path = %cfg.path, hooks = ?cfg.hooks, "loaded filter plugin");
                Some(FilterPlugin::new(cfg.name.clone(), loader, hooks))
            })
            .collect();

        let submit_plugins: Vec<SubmitPlugin> = config.submit_plugins.iter()
            .filter_map(|cfg| {
                let loader = Arc::new(
                    crate::plugin::loader::PluginLoader::new(&cfg.path)
                        .unwrap_or_else(|e| panic!("Failed to load submit plugin {}: {}", cfg.name, e))
                );
                let hooks: Vec<HookType> = cfg.hooks.iter()
                    .filter_map(|h| HookType::from_str(h))
                    .collect();
                Some(SubmitPlugin { name: cfg.name.clone(), loader, hooks })
            })
            .collect();

        Self {
            filter_chain: FilterChain::new(filter_plugins),
            submitter: Submitter::new(submit_plugins),
            upstream_host: config.upstream.host.clone(),
            upstream_port: config.upstream.port,
        }
    }

    pub fn create_service_with_name(self, name: &'static str) -> pingora::services::listening::Service<pingora::proxy::HttpProxy<Self, ()>> {
        let conf = Arc::new(ServerConf::default());
        http_proxy_service_with_name(&conf, self, name)
    }
}
