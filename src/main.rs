mod config;
mod plugin;
mod proxy;

use pingora::server::Server;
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

    tracing::info!(host = %config.upstream.host, port = %config.upstream.port, "Starting proxy");

    let proxy = ProxyServer::from_config(&config);
    let service = proxy.create_service_with_name("stream_plugin_proxy");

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
