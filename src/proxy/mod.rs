use async_trait::async_trait;
use pingora::proxy::{ProxyHttp, Session};
use pingora::Error;
use pingora::upstreams::peer::HttpPeer;
use pingora::proxy::http_proxy_service;
use pingora::proxy::http_proxy_service_with_name;
use pingora::services::Service;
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
}

impl Clone for ProxyContext {
    fn clone(&self) -> Self {
        ProxyContext {
            plugin_ctx: self.plugin_ctx.clone(),
        }
    }
}

#[async_trait]
impl ProxyHttp for ProxyServer {
    type CTX = ProxyContext;

    fn new_ctx(&self) -> Self::CTX {
        ProxyContext {
            plugin_ctx: PluginContext::new(),
        }
    }

    async fn upstream_peer(
        &self,
        _session: &mut Session,
        _ctx: &mut Self::CTX,
    ) -> Result<Box<HttpPeer>, Box<Error>> {
        let addr = format!("{}:{}", self.upstream_host, self.upstream_port);
        Ok(Box::new(HttpPeer::new(addr, false, "upstream".to_string())))
    }

    async fn early_request_filter(
        &self,
        session: &mut Session,
        ctx: &mut Self::CTX,
    ) -> Result<(), Box<Error>> {
        let result = self.filter_chain.call_hook(
            HookType::EarlyRequestFilter,
            &ctx.plugin_ctx,
        );

        match result {
            HookResult::Skip => {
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
        let result = self.filter_chain.call_hook(
            HookType::RequestFilter,
            &mut ctx.plugin_ctx,
        );

        match result {
            HookResult::Skip => {
                session.respond_error(403).await?;
                Ok(true)
            }
            HookResult::Continue => Ok(false),
        }
    }

    async fn logging(
        &self,
        _session: &mut Session,
        _e: Option<&Error>,
        ctx: &mut Self::CTX,
    ) {
        self.submitter.trigger(HookType::Logging, &ctx.plugin_ctx).await;
    }

    async fn upstream_request_filter(
        &self,
        _session: &mut Session,
        _upstream_request: &mut pingora::http::RequestHeader,
        ctx: &mut Self::CTX,
    ) -> Result<(), Box<Error>> {
        let _ = self.filter_chain.call_hook(
            HookType::UpstreamRequestFilter,
            &ctx.plugin_ctx,
        );
        Ok(())
    }

    async fn upstream_response_filter(
        &self,
        _session: &mut Session,
        _upstream_response: &mut pingora::http::ResponseHeader,
        ctx: &mut Self::CTX,
    ) -> Result<(), Box<Error>> {
        let _ = self.filter_chain.call_hook(
            HookType::UpstreamResponseFilter,
            &ctx.plugin_ctx,
        );
        Ok(())
    }

    async fn proxy_upstream_filter(
        &self,
        session: &mut Session,
        ctx: &mut Self::CTX,
    ) -> Result<bool, Box<Error>> {
        let result = self.filter_chain.call_hook(
            HookType::ProxyUpstreamFilter,
            &ctx.plugin_ctx,
        );

        match result {
            HookResult::Skip => Ok(true),
            HookResult::Continue => Ok(false),
        }
    }

    fn upstream_response_body_filter(
        &self,
        _session: &mut Session,
        body: &mut Option<bytes::Bytes>,
        end_of_stream: bool,
        ctx: &mut Self::CTX,
    ) -> Result<Option<std::time::Duration>, Box<Error>> {
        let _ = self.filter_chain.call_body_hook(
            HookType::UpstreamResponseBodyFilter,
            &ctx.plugin_ctx,
            body,
            end_of_stream,
        );
        Ok(None)
    }

    async fn response_filter(
        &self,
        _session: &mut Session,
        _upstream_response: &mut pingora::http::ResponseHeader,
        ctx: &mut Self::CTX,
    ) -> Result<(), Box<Error>> {
        let _ = self.filter_chain.call_hook(
            HookType::ResponseFilter,
            &ctx.plugin_ctx,
        );
        Ok(())
    }

    fn response_body_filter(
        &self,
        _session: &mut Session,
        body: &mut Option<bytes::Bytes>,
        end_of_stream: bool,
        ctx: &mut Self::CTX,
    ) -> Result<Option<std::time::Duration>, Box<Error>> {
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
        let _ = self.filter_chain.call_hook(
            HookType::ResponseTrailerFilter,
            &ctx.plugin_ctx,
        );
        Ok(None)
    }

    async fn request_body_filter(
        &self,
        _session: &mut Session,
        body: &mut Option<bytes::Bytes>,
        end_of_stream: bool,
        ctx: &mut Self::CTX,
    ) -> Result<(), Box<Error>> {
        let _ = self.filter_chain.call_body_hook(
            HookType::RequestBodyFilter,
            &ctx.plugin_ctx,
            body,
            end_of_stream,
        );
        Ok(())
    }
}

impl ProxyServer {
    pub fn from_config(config: &AppConfig) -> Self {
        let filter_plugins: Vec<FilterPlugin> = config.filter_chain.iter()
            .filter_map(|cfg| {
                let loader = Arc::new(
                    crate::plugin::loader::PluginLoader::new(&cfg.path)
                        .expect(&format!("Failed to load plugin: {}", cfg.name))
                );
                let hooks: Vec<HookType> = cfg.hooks.iter()
                    .filter_map(|h| HookType::from_str(h))
                    .collect();
                Some(FilterPlugin::new(cfg.name.clone(), loader, hooks))
            })
            .collect();

        let submit_plugins: Vec<SubmitPlugin> = config.submit_plugins.iter()
            .filter_map(|cfg| {
                let loader = Arc::new(
                    crate::plugin::loader::PluginLoader::new(&cfg.path)
                        .expect(&format!("Failed to load submit plugin: {}", cfg.name))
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

    pub fn create_service(self) -> impl Service + Send + Sync + 'static {
        let conf = Arc::new(ServerConf::default());
        http_proxy_service(&conf, self)
    }

    pub fn create_service_with_name(self, name: &'static str) -> impl Service + Send + Sync + 'static {
        let conf = Arc::new(ServerConf::default());
        http_proxy_service_with_name(&conf, self, name)
    }
}