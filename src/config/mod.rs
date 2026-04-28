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
pub struct ListenConfig {
    pub addr: String,
}

impl Default for ListenConfig {
    fn default() -> Self {
        Self { addr: "0.0.0.0:6188".to_string() }
    }
}

#[derive(Debug, Deserialize, Clone)]
pub struct AppConfig {
    #[serde(default)]
    pub listen: ListenConfig,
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
    pub fn validate(&self) -> Result<(), ConfigError> {
        for plugin in &self.filter_chain {
            if !std::path::Path::new(&plugin.path).exists() {
                return Err(ConfigError::PluginNotFound(plugin.path.clone()));
            }
        }
        for plugin in &self.submit_plugins {
            if !std::path::Path::new(&plugin.path).exists() {
                return Err(ConfigError::PluginNotFound(plugin.path.clone()));
            }
        }
        Ok(())
    }

    pub fn load(path: impl Into<PathBuf>) -> Result<Self, ConfigError> {
        let path = path.into();
        let content = std::fs::read_to_string(&path)
            .map_err(|e| ConfigError::Io(e.to_string()))?;
        let config: AppConfig = serde_yaml::from_str(&content)
            .map_err(|e| ConfigError::Parse(e.to_string()))?;
        config.validate()?;
        Ok(config)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("IO error: {0}")]
    Io(String),
    #[error("Parse error: {0}")]
    Parse(String),
    #[error("Plugin not found: {0}")]
    PluginNotFound(String),
}
