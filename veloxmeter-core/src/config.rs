//! Application configuration persistence (credentials, proxy, ssh, refresh).

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::usage::ExecutionMode;

/// Default auto-refresh interval (5 minutes), in seconds.
pub const DEFAULT_REFRESH_SECS: u64 = 300;

/// Full application configuration, persisted as JSON.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    /// Credential key-value pairs (API keys, cookies, tokens).
    #[serde(default)]
    pub credentials: HashMap<String, String>,
    /// Default execution mode for data fetching.
    #[serde(default = "default_execution_mode")]
    pub execution_mode: ExecutionMode,
    /// Auto-refresh interval in seconds (default 300).
    #[serde(default = "default_refresh")]
    pub refresh_interval_secs: u64,
}

fn default_refresh() -> u64 {
    DEFAULT_REFRESH_SECS
}

fn default_execution_mode() -> ExecutionMode {
    ExecutionMode::Local
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            credentials: HashMap::new(),
            execution_mode: ExecutionMode::Local,
            refresh_interval_secs: DEFAULT_REFRESH_SECS,
        }
    }
}

impl AppConfig {
    /// Resolve the per-user config directory (`<config>/veloxmeter`).
    pub fn config_dir() -> anyhow::Result<PathBuf> {
        let base = config_root()
            .ok_or_else(|| anyhow::anyhow!("cannot resolve config directory"))?;
        Ok(base.join("veloxmeter"))
    }

    /// Full path to the persisted config file.
    pub fn file_path() -> anyhow::Result<PathBuf> {
        Ok(Self::config_dir()?.join("config.json"))
    }

    /// Load config from disk, falling back to defaults when absent or invalid.
    pub fn load() -> Self {
        if let Ok(path) = Self::file_path() {
            if let Ok(text) = std::fs::read_to_string(path) {
                if let Ok(cfg) = serde_json::from_str::<AppConfig>(&text) {
                    return cfg;
                }
            }
        }
        Self::default()
    }

    /// Persist the config to disk.
    pub fn save(&self) -> anyhow::Result<()> {
        let dir = Self::config_dir()?;
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("config.json");
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(path, json)?;
        Ok(())
    }

    /// Apply credential entries to the process environment.
    pub fn apply_to_env(&self) {
        for (k, v) in &self.credentials {
            std::env::set_var(k, v);
        }
    }
}

#[cfg(target_os = "windows")]
fn config_root() -> Option<PathBuf> {
    std::env::var("APPDATA").ok().map(PathBuf::from)
}
#[cfg(not(target_os = "windows"))]
fn config_root() -> Option<PathBuf> {
    std::env::var("XDG_CONFIG_HOME")
        .ok()
        .map(PathBuf::from)
        .or_else(|| std::env::var("HOME").ok().map(|h| PathBuf::from(h).join(".config")))
}
