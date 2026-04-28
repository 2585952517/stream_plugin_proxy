use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Deserialize, Clone)]
pub struct FilterPluginConfig {
    pub name: String,
    pub path: String,
    #[serde(default)]
    pub hooks: Vec<String>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct SubmitPluginConfig {
    pub name: String,
    pub path: String,
    #[serde(default)]
    pub hooks: Vec<String>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct AppConfig {
    #[serde(default)]
    pub filter_chain: Vec<FilterPluginConfig>,
    #[serde(default)]
    pub submit_plugins: Vec<SubmitPluginConfig>,
    #[serde(default)]
    pub upstream: UpstreamConfig,
}

#[derive(Debug, Deserialize, Clone)]
pub struct UpstreamConfig {
    pub host: String,
    pub port: u16,
}

impl Default for UpstreamConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: 8080,
        }
    }
}

impl AppConfig {
    pub fn load(path: impl Into<PathBuf>) -> Result<Self, ConfigError> {
        let path = path.into();
        let content = std::fs::read_to_string(&path)
            .map_err(|e| ConfigError::Io(e.to_string()))?;
        serde_yaml::from_str(&content)
            .map_err(|e| ConfigError::Parse(e.to_string()))
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("IO error: {0}")]
    Io(String),
    #[error("Parse error: {0}")]
    Parse(String),
}
