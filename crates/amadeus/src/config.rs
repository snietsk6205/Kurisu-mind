//! One small TOML file. Everything has a default, so it may not exist at all.

use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::PathBuf;

pub const TEMPLATE: &str = include_str!("../assets/config.toml");

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub model: ModelConfig,
    /// Overrides the default place for memory.db.
    pub memory: Option<PathBuf>,
    /// Sleep by herself when a new day has started.
    pub auto_sleep: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ModelConfig {
    pub backend: String,
    pub name: String,
    pub url: String,
    pub context: u32,
    /// Replies she tries out before sending the best. 1 is fastest.
    pub drafts: usize,
    /// Extra options for the llama-server that Amadeus starts.
    pub args: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self { model: ModelConfig::default(), memory: None, auto_sleep: true }
    }
}

impl Default for ModelConfig {
    fn default() -> Self {
        Self {
            backend: "llamacpp".into(),
            name: "mradermacher/Gemma-4-26B-A4B-StyleTune-V2-i1-GGUF/Gemma-4-26B-A4B-StyleTune-V2.i1-IQ4_XS.gguf".into(),
            url: String::new(),
            context: 16384,
            drafts: 3,
            args: vec![],
        }
    }
}

impl ModelConfig {
    pub fn url_or(&self, default: &str) -> String {
        let u = if self.url.is_empty() { default } else { &self.url };
        u.trim_end_matches('/').to_string()
    }
}

fn home(var: &str, fallback: &str) -> PathBuf {
    // AMADEUS_HOME keeps everything in one folder, for tests and portable installs.
    if let Some(h) = std::env::var_os("AMADEUS_HOME") {
        return h.into();
    }
    let base = std::env::var_os(var)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(fallback));
    base.join("amadeus")
}

pub fn data() -> PathBuf {
    home("XDG_DATA_HOME", ".local/share")
}

pub fn path() -> PathBuf {
    home("XDG_CONFIG_HOME", ".config").join("config.toml")
}

impl Config {
    pub fn load() -> Result<Self> {
        let p = path();
        match std::fs::read_to_string(&p) {
            Ok(s) => toml::from_str(&s).with_context(|| format!("{} has a mistake in it", p.display())),
            Err(_) => Ok(Self::default()),
        }
    }

    pub fn db(&self) -> PathBuf {
        self.memory.clone().unwrap_or_else(|| data().join("memory.db"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_template_is_valid_and_matches_the_defaults() {
        let c: Config = toml::from_str(TEMPLATE).unwrap();
        let d = Config::default();
        assert_eq!(
            (c.model.backend, c.model.name, c.model.context, c.model.drafts),
            (d.model.backend, d.model.name, d.model.context, d.model.drafts)
        );
        assert!(toml::from_str::<Config>("[model]\nnmae = 'x'").is_err(), "typos are reported");
    }
}
