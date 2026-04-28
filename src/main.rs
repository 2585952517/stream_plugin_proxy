mod config;
mod plugin;
mod proxy;

use pingora::server::{Configuration, Server};
use pingora::apps::HttpServer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use stream_plugin_proxy::config::AppConfig;
use stream_plugin_proxy::proxy::ProxyServer;

fn main() {
    tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer())
        .with(tracing_subscriber::EnvFilter::from_default_env()
            .add_directive("stream_plugin_proxy=info".parse().unwrap()))
        .init();

    let config = AppConfig::load("config.yaml")
        .expect("Failed to load config");

    let proxy = ProxyServer::from_config(&config);

    let mut server = Server::new(None).expect("Failed to create server");
    server.bootstrap();

    let mut app = HttpServer::new(proxy);
    app.add_tcp("0.0.0.0:8080").expect("Failed to bind");

    server.add_service(app);
    server.run_forever();
}