mod config;
mod plugin;
mod proxy;

use std::sync::Arc;

use pingora::proxy::http_proxy_service_with_name;
use pingora::server::Server;
use pingora::server::configuration::ServerConf;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use crate::config::AppConfig;
use crate::proxy::ProxyServer;

fn main() {
    tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer())
        .with(tracing_subscriber::EnvFilter::from_default_env()
            .add_directive("stream_plugin_proxy=info".parse().unwrap()))
        .init();

    let config = match AppConfig::load("config.yaml") {
        Ok(c) => c,
        Err(e) => {
            tracing::error!(error = %e, "Failed to load config");
            std::process::exit(1);
        }
    };

    tracing::info!(
        listen = %config.listen.addr,
        upstream = %format!("{}:{}", config.upstream.host, config.upstream.port),
        "Starting proxy"
    );

    let proxy = ProxyServer::from_config(&config);
    let conf = Arc::new(ServerConf::default());
    let mut service = http_proxy_service_with_name(&conf, proxy, "stream_plugin_proxy");
    service.add_tcp(&config.listen.addr);

    let mut server = match Server::new(None) {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "Failed to create server");
            std::process::exit(1);
        }
    };

    server.add_service(service);
    server.bootstrap();
    server.run_forever();
}
