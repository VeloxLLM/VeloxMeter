//! Application configuration persistence (credentials, proxy, ssh, refresh).

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::usage::{ExecutionMode, FetchMethod};

/// Auto-refresh uses a fresh random delay inside this range for every cycle.
pub const DEFAULT_REFRESH_SECS: u64 = 90;
pub const MIN_REFRESH_SECS: u64 = 60;
pub const MAX_REFRESH_SECS: u64 = 120;
pub const DEFAULT_WARNING_PERCENT: f64 = 20.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountAuthMethod {
    #[default]
    Cookie,
    AccessToken,
    CodexLocal,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AccountProxy {
    pub url: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderAccount {
    pub id: String,
    pub provider: String,
    pub alias: String,
    #[serde(default)]
    pub cookie: String,
    #[serde(default)]
    pub access_token: String,
    #[serde(default)]
    pub auth_method: AccountAuthMethod,
    #[serde(default)]
    pub proxy: Option<AccountProxy>,
    #[serde(default)]
    pub warning_percent: Option<f64>,
}

/// Full application configuration, persisted as JSON.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    /// User-created provider accounts. Multiple accounts may use the same provider.
    #[serde(default)]
    pub provider_accounts: Vec<ProviderAccount>,
    /// Remaining quota percentage at or below which an account is highlighted.
    #[serde(default = "default_warning_percent")]
    pub global_warning_percent: f64,
    /// Credential key-value pairs (API keys, cookies, tokens).
    #[serde(default)]
    pub credentials: HashMap<String, String>,
    /// Fetch strategy selected for each manually added provider. Missing
    /// entries intentionally default to API.
    #[serde(default)]
    pub provider_methods: HashMap<String, FetchMethod>,
    /// Default execution mode for data fetching.
    #[serde(default = "default_execution_mode")]
    pub execution_mode: ExecutionMode,
    /// Compatibility midpoint exposed to older clients. Actual refreshes use
    /// a fresh random 60–120 second delay.
    #[serde(default = "default_refresh")]
    pub refresh_interval_secs: u64,
}

fn default_refresh() -> u64 {
    DEFAULT_REFRESH_SECS
}

fn default_warning_percent() -> f64 {
    DEFAULT_WARNING_PERCENT
}

fn default_execution_mode() -> ExecutionMode {
    ExecutionMode::Local
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            provider_accounts: Vec::new(),
            global_warning_percent: DEFAULT_WARNING_PERCENT,
            credentials: HashMap::new(),
            provider_methods: HashMap::new(),
            execution_mode: ExecutionMode::Local,
            refresh_interval_secs: DEFAULT_REFRESH_SECS,
        }
    }
}

impl AppConfig {
    /// Selected fetch method for a provider. API is the product default.
    pub fn provider_method(&self, provider: &str) -> FetchMethod {
        self.provider_methods
            .get(provider)
            .copied()
            .unwrap_or_default()
    }

    /// Validate values that can be changed through the local HTTP API.
    pub fn validate(&self) -> anyhow::Result<()> {
        if !(MIN_REFRESH_SECS..=MAX_REFRESH_SECS).contains(&self.refresh_interval_secs) {
            anyhow::bail!(
                "refresh_interval_secs must be between {MIN_REFRESH_SECS} and {MAX_REFRESH_SECS}"
            );
        }
        for account in &self.provider_accounts {
            if account.id.trim().is_empty()
                || !matches!(account.provider.as_str(), "opencode" | "chatgpt")
                || account.alias.trim().is_empty()
            {
                anyhow::bail!("provider account is incomplete");
            }
            match (account.provider.as_str(), account.auth_method) {
                ("opencode", AccountAuthMethod::Cookie) if !account.cookie.trim().is_empty() => {}
                ("chatgpt", AccountAuthMethod::Cookie) if !account.cookie.trim().is_empty() => {}
                ("chatgpt", AccountAuthMethod::AccessToken)
                    if !account.access_token.trim().is_empty() => {}
                ("chatgpt", AccountAuthMethod::CodexLocal) => {}
                _ => anyhow::bail!("provider account credentials are incomplete"),
            }
            if let Some(proxy) = &account.proxy {
                validate_socks5_proxy(proxy)?;
            }
            if account
                .warning_percent
                .is_some_and(|value| !(0.0..=100.0).contains(&value))
            {
                anyhow::bail!("account warning percentage must be between 0 and 100");
            }
        }
        if !(0.0..=100.0).contains(&self.global_warning_percent) {
            anyhow::bail!("global warning percentage must be between 0 and 100");
        }
        match &self.execution_mode {
            ExecutionMode::Local => {}
            ExecutionMode::Proxy { url, .. } if url.trim().is_empty() => {
                anyhow::bail!("proxy url is required")
            }
            ExecutionMode::Ssh { host, user, .. }
                if host.trim().is_empty() || user.trim().is_empty() =>
            {
                anyhow::bail!("ssh host and user are required")
            }
            _ => {}
        }
        for (key, value) in &self.credentials {
            if key.ends_with("_URL") && !value.trim().is_empty() {
                let url = reqwest::Url::parse(value)
                    .map_err(|_| anyhow::anyhow!("{key} must be a valid HTTP(S) URL"))?;
                if !matches!(url.scheme(), "http" | "https") {
                    anyhow::bail!("{key} must use http or https");
                }
            }
        }
        Ok(())
    }

    /// Resolve the per-user config directory (`<config>/veloxmeter`).
    pub fn config_dir() -> anyhow::Result<PathBuf> {
        let base =
            config_root().ok_or_else(|| anyhow::anyhow!("cannot resolve config directory"))?;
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
                if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(&text) {
                    if !(MIN_REFRESH_SECS..=MAX_REFRESH_SECS).contains(&cfg.refresh_interval_secs) {
                        cfg.refresh_interval_secs = DEFAULT_REFRESH_SECS;
                    }
                    if cfg.provider_accounts.is_empty() {
                        if let Some(cookie) = cfg.credentials.remove("OPENCODE_COOKIE") {
                            if !cookie.trim().is_empty() {
                                cfg.provider_accounts.push(ProviderAccount {
                                    id: "opencode-legacy".to_string(),
                                    provider: "opencode".to_string(),
                                    alias: "OpenCode".to_string(),
                                    cookie,
                                    access_token: String::new(),
                                    auth_method: AccountAuthMethod::Cookie,
                                    proxy: None,
                                    warning_percent: None,
                                });
                            }
                        }
                    }
                    if !cfg.provider_accounts.is_empty() {
                        cfg.execution_mode = ExecutionMode::Local;
                    }
                    return cfg;
                }
            }
        }
        Self::default()
    }

    /// Persist the config to disk.
    pub fn save(&self) -> anyhow::Result<()> {
        self.validate()?;
        let dir = Self::config_dir()?;
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("config.json");
        let temporary = dir.join("config.json.tmp");
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(&temporary, json)?;
        if path.exists() {
            std::fs::remove_file(&path)?;
        }
        std::fs::rename(temporary, path)?;
        Ok(())
    }

    /// Apply credential entries to the process environment.
    pub fn apply_to_env(&self) {
        for (k, v) in &self.credentials {
            std::env::set_var(k, v);
        }
    }
}

fn validate_socks5_proxy(proxy: &AccountProxy) -> anyhow::Result<()> {
    let url = reqwest::Url::parse(proxy.url.trim())
        .map_err(|_| anyhow::anyhow!("SOCKS5 proxy URL is invalid"))?;
    if !matches!(url.scheme(), "socks5" | "socks5h") {
        anyhow::bail!("SOCKS5 proxy URL must use socks5:// or socks5h://");
    }
    if url.host_str().is_none() || url.port().is_none() {
        anyhow::bail!("SOCKS5 proxy URL must include a host and port");
    }
    if !url.username().is_empty() || url.password().is_some() {
        anyhow::bail!("put SOCKS5 username and password in their separate fields");
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn config_root() -> Option<PathBuf> {
    std::env::var("APPDATA").ok().map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_method_defaults_to_api() {
        let config = AppConfig::default();
        assert_eq!(config.provider_method("opencode_go"), FetchMethod::Api);
    }

    #[test]
    fn provider_method_round_trips_as_snake_case() {
        let mut config = AppConfig::default();
        config
            .provider_methods
            .insert("opencode_zen".to_string(), FetchMethod::CookieCurl);
        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("cookie_curl"));
        let decoded: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(
            decoded.provider_method("opencode_zen"),
            FetchMethod::CookieCurl
        );
    }

    #[test]
    fn chatgpt_codex_local_account_and_socks5_proxy_validate() {
        let mut config = AppConfig::default();
        config.provider_accounts.push(ProviderAccount {
            id: "chatgpt-test".to_string(),
            provider: "chatgpt".to_string(),
            alias: "ChatGPT".to_string(),
            cookie: String::new(),
            access_token: String::new(),
            auth_method: AccountAuthMethod::CodexLocal,
            proxy: Some(AccountProxy {
                url: "socks5h://127.0.0.1:1080".to_string(),
                username: String::new(),
                password: String::new(),
            }),
            warning_percent: None,
        });
        assert!(config.validate().is_ok());
    }

    #[test]
    fn proxy_credentials_must_not_be_embedded_in_url() {
        let proxy = AccountProxy {
            url: "socks5://user:secret@127.0.0.1:1080".to_string(),
            ..AccountProxy::default()
        };
        assert!(validate_socks5_proxy(&proxy).is_err());
    }
}
#[cfg(not(target_os = "windows"))]
fn config_root() -> Option<PathBuf> {
    std::env::var("XDG_CONFIG_HOME")
        .ok()
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(|h| PathBuf::from(h).join(".config"))
        })
}
