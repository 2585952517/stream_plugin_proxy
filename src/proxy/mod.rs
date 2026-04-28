use async_trait::async_trait;
use pingora::proxy::{http_proxy, ProxyHttp};
use pingora::Error;
use std::sync::Arc;

use crate::plugin::context::PluginContext;
use crate::plugin::filter_chain::{FilterChain, FilterPlugin};
use crate::plugin::hooks::{HookResult, HookType};
use crate::plugin::submitter::{SubmitPlugin, Submitter};
use crate::config::AppConfig;
use crate::proxy::session::ProxySession;

pub struct ProxyServer {
    pub filter_chain: FilterChain,
    pub submitter: Submitter,
}

#[async_trait]
impl ProxyHttp for ProxyServer {
    type Session = ProxySession;

    fn new_session(&self, _session: pingora::proxy::Session) -> Self::Session {
        ProxySession::new()
    }

    async fn request_filter(&self, session: &mut Self::Session) -> Result<(), Error> {
        let ctx = PluginContext::new();
        session.set_plugin_context(ctx);

        let result = self.filter_chain.call_hook(
            HookType::RequestFilter,
            session.plugin_context().as_ptr() as *mut std::ffi::c_void
        );

        match result {
            HookResult::Skip => Err(Error::new(
                pingora::ErrorType::CustomError("Plugin filtered request".to_string()),
                "",
                None,
            )),
            HookResult::Continue => Ok(()),
        }
    }

    async fn logging(&self, session: &mut Self::Session, _error: Option<Error>) {
        self.submitter.trigger(
            HookType::Logging,
            session.plugin_context().as_ptr() as *mut std::ffi::c_void
        );
    }
}

impl ProxyServer {
    pub fn from_config(config: &AppConfig) -> Self {
        let filter_plugins: Vec<FilterPlugin> = config.filter_chain.iter()
            .filter_map(|cfg| {
                let loader = Arc::new(
                    libloading::Library::new(&cfg.path)
                        .expect(&format!("Failed to load plugin: {}", cfg.name))
                );
                let hooks: Vec<HookType> = cfg.hooks.iter()
                    .filter_map(|h| HookType::from_str(h))
                    .collect();
                Some(FilterPlugin { name: cfg.name.clone(), loader, hooks })
            })
            .collect();

        let submit_plugins: Vec<SubmitPlugin> = config.submit_plugins.iter()
            .filter_map(|cfg| {
                let loader = Arc::new(
                    libloading::Library::new(&cfg.path)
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
        }
    }
}
