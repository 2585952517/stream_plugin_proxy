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

    let config = AppConfig::load("config.yaml")
        .expect("Failed to load config");

    let proxy = ProxyServer::from_config(&config);
    let service = proxy.create_service_with_name("stream_plugin_proxy");

    let mut server = Server::new(None).expect("Failed to create server");
    server.add_service(service);
    server.bootstrap();
    server.run_forever();
}