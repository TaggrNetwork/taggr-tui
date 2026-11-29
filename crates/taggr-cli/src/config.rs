//! `~/.config/taggr-cli/config.toml` (`TAGGR_CLI_CONFIG` overrides). Every key is optional.

use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Taggr canister id.
    pub canister: String,
    /// IC API boundary node; anything else is a local replica.
    pub url: String,
    /// Domain configuration the backend filters realms by.
    pub domain: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            canister: "6qfxa-ryaaa-aaaai-qbhsq-cai".into(),
            url: "https://icp-api.io".into(),
            domain: "6qfxa-ryaaa-aaaai-qbhsq-cai.icp.net".into(),
        }
    }
}

impl Config {
    pub fn load() -> Result<Config> {
        let path = std::env::var_os("TAGGR_CLI_CONFIG")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                dirs::config_dir()
                    .unwrap_or_default()
                    .join("taggr-cli/config.toml")
            });
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Ok(Config::default());
        };
        toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))
    }
}

/// Where the session key (hex Ed25519 seed) is kept, mode 0600.
pub fn session_file() -> PathBuf {
    std::env::var_os("TAGGR_CLI_SESSION")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            dirs::data_dir()
                .unwrap_or_default()
                .join("taggr-cli/session")
        })
}
