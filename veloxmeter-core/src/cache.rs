//! Cached provider snapshots with serialized background/manual refreshes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tokio::sync::{Mutex as AsyncMutex, Notify, RwLock};

use crate::config::AppConfig;
use crate::provider::all_providers;
use crate::provider::chatgpt::fetch_account_usage as fetch_chatgpt_account_usage;
use crate::provider::opencode::fetch_account_cookie_usage;
use crate::usage::{ExecutionMode, UsageQuota};

/// One configured provider's latest result.
#[derive(Debug, Clone, Serialize)]
pub struct ProviderUsage {
    pub account_id: String,
    pub alias: String,
    pub name: String,
    pub description: String,
    pub method: String,
    pub mode: String,
    pub warning_percent: f64,
    pub warning: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub quotas: Vec<UsageQuota>,
    /// Unix timestamp of the last successful refresh.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<u64>,
    /// True when the last attempt failed and quotas came from an older success.
    pub stale: bool,
}

pub struct UsageCache {
    data: Arc<RwLock<HashMap<String, ProviderUsage>>>,
    config: Arc<RwLock<AppConfig>>,
    notify: Arc<Notify>,
    task: Arc<Mutex<Option<tokio::task::JoinHandle<()>>>>,
    refresh_lock: Arc<AsyncMutex<()>>,
    persist_config: bool,
}

impl UsageCache {
    pub fn new(config: AppConfig) -> Arc<Self> {
        Self::with_persistence(config, true)
    }

    /// Build an isolated cache whose configuration changes are kept in memory.
    /// This is used by API tests so they never touch the user's real config.
    pub fn new_ephemeral(config: AppConfig) -> Arc<Self> {
        Self::with_persistence(config, false)
    }

    fn with_persistence(config: AppConfig, persist_config: bool) -> Arc<Self> {
        let cache = Arc::new(Self {
            data: Arc::new(RwLock::new(HashMap::new())),
            config: Arc::new(RwLock::new(config)),
            notify: Arc::new(Notify::new()),
            task: Arc::new(Mutex::new(None)),
            refresh_lock: Arc::new(AsyncMutex::new(())),
            persist_config,
        });
        cache.spawn_background();
        cache.trigger_refresh();
        cache
    }

    pub async fn snapshot(&self) -> Vec<ProviderUsage> {
        let data = self.data.read().await;
        let mut values: Vec<_> = data.values().cloned().collect();
        values.sort_by(|left, right| left.alias.cmp(&right.alias));
        values
    }

    pub async fn snapshot_one(&self, name: &str) -> Option<ProviderUsage> {
        self.data.read().await.get(name).cloned()
    }

    pub async fn set_config(&self, config: AppConfig) -> anyhow::Result<()> {
        config.validate()?;
        if self.persist_config {
            config.save()?;
        }
        config.apply_to_env();
        *self.config.write().await = config;
        self.trigger_refresh();
        Ok(())
    }

    pub async fn config(&self) -> AppConfig {
        self.config.read().await.clone()
    }

    pub fn trigger_refresh(&self) {
        self.notify.notify_one();
    }

    /// Run one complete refresh. Calls are serialized so timer, tray and API
    /// refreshes cannot duplicate provider requests.
    pub async fn refresh_all(&self) {
        let _guard = self.refresh_lock.lock().await;
        refresh_into(&self.config, &self.data).await;
    }

    fn spawn_background(&self) {
        let notify = Arc::clone(&self.notify);
        let config = Arc::clone(&self.config);
        let data = Arc::clone(&self.data);
        let refresh_lock = Arc::clone(&self.refresh_lock);
        let handle = tokio::spawn(async move {
            loop {
                let interval = randomized_refresh_secs();
                tokio::select! {
                    _ = tokio::time::sleep(std::time::Duration::from_secs(interval)) => {}
                    _ = notify.notified() => {}
                }
                let _guard = refresh_lock.lock().await;
                refresh_into(&config, &data).await;
            }
        });
        *self.task.lock().expect("background task mutex poisoned") = Some(handle);
    }
}

impl Drop for UsageCache {
    fn drop(&mut self) {
        if let Ok(mut task) = self.task.lock() {
            if let Some(handle) = task.take() {
                handle.abort();
            }
        }
    }
}

async fn refresh_into(
    config: &Arc<RwLock<AppConfig>>,
    data: &Arc<RwLock<HashMap<String, ProviderUsage>>>,
) {
    let config = config.read().await.clone();
    config.apply_to_env();
    let mode = config.execution_mode.clone();
    if !config.provider_accounts.is_empty() {
        refresh_accounts(&config, data).await;
        return;
    }
    let providers: Vec<_> = all_providers()
        .into_iter()
        .filter(|provider| {
            provider.is_configured(&config.credentials, config.provider_method(provider.name()))
        })
        .collect();

    let previous = data.read().await.clone();
    let mut handles = Vec::with_capacity(providers.len());
    for provider in providers {
        let mode = mode.clone();
        let method = config.provider_method(provider.name());
        handles.push(tokio::spawn(async move {
            let result = provider.fetch_usage(&method, &mode).await;
            (
                provider.name().to_string(),
                provider.description().to_string(),
                method,
                result,
            )
        }));
    }

    let mut next = HashMap::new();
    for handle in handles {
        let Ok((name, description, method, result)) = handle.await else {
            continue;
        };
        let usage = match result {
            Ok(quotas) => ProviderUsage {
                account_id: name.clone(),
                alias: description.clone(),
                name: name.clone(),
                description,
                method: method.as_str().to_string(),
                mode: mode_kind(&mode),
                warning_percent: config.global_warning_percent,
                warning: false,
                error: None,
                quotas,
                updated_at: Some(unix_now()),
                stale: false,
            },
            Err(error) => {
                let old = previous.get(&name);
                ProviderUsage {
                    account_id: name.clone(),
                    alias: description.clone(),
                    name: name.clone(),
                    description,
                    method: method.as_str().to_string(),
                    mode: mode_kind(&mode),
                    warning_percent: config.global_warning_percent,
                    warning: false,
                    error: Some(error.to_string()),
                    quotas: old.map(|value| value.quotas.clone()).unwrap_or_default(),
                    updated_at: old.and_then(|value| value.updated_at),
                    stale: old.is_some_and(|value| !value.quotas.is_empty()),
                }
            }
        };
        next.insert(name, usage);
    }
    *data.write().await = next;
}

async fn refresh_accounts(config: &AppConfig, data: &Arc<RwLock<HashMap<String, ProviderUsage>>>) {
    let previous = data.read().await.clone();
    let mut handles = Vec::with_capacity(config.provider_accounts.len());
    for account in &config.provider_accounts {
        let account = account.clone();
        let warning_percent = account
            .warning_percent
            .unwrap_or(config.global_warning_percent);
        handles.push(tokio::spawn(async move {
            let mode = account_mode(&account);
            let mut quotas = Vec::new();
            let mut errors = Vec::new();
            match account.provider.as_str() {
                "opencode" => {
                    let (go, zen) = tokio::join!(
                        fetch_account_cookie_usage("opencode_go", &account.cookie, &mode),
                        fetch_account_cookie_usage("opencode_zen", &account.cookie, &mode),
                    );
                    match go {
                        Ok(mut values) => quotas.append(&mut values),
                        Err(error) => errors.push(format!("Go：{error}")),
                    }
                    match zen {
                        Ok(mut values) => quotas.append(&mut values),
                        Err(error) => errors.push(format!("Zen：{error}")),
                    }
                }
                "chatgpt" => match fetch_chatgpt_account_usage(&account, &mode).await {
                    Ok(mut values) => quotas.append(&mut values),
                    Err(error) => errors.push(error.to_string()),
                },
                _ => errors.push("不支持的供应商".to_string()),
            }
            (
                account.id,
                account.alias,
                account.provider,
                warning_percent,
                mode_kind(&mode),
                quotas,
                errors,
            )
        }));
    }

    let mut next = HashMap::new();
    for handle in handles {
        let Ok((id, alias, provider, warning_percent, mode, mut quotas, errors)) = handle.await
        else {
            continue;
        };
        let old = previous.get(&id);
        let has_fresh_data = !quotas.is_empty();
        if !has_fresh_data {
            quotas = old.map(|value| value.quotas.clone()).unwrap_or_default();
        }
        let warning = has_quota_warning(&quotas, warning_percent);
        next.insert(
            id.clone(),
            ProviderUsage {
                account_id: id,
                alias,
                name: provider.clone(),
                description: if provider == "chatgpt" {
                    "ChatGPT · Plus/Pro/Codex 额度".to_string()
                } else {
                    "OpenCode · Go 用量与 Zen 余额".to_string()
                },
                method: if provider == "chatgpt" {
                    "api".to_string()
                } else {
                    "cookie".to_string()
                },
                mode,
                warning_percent,
                warning,
                error: (!errors.is_empty()).then(|| errors.join("；")),
                quotas,
                updated_at: if has_fresh_data {
                    Some(unix_now())
                } else {
                    old.and_then(|value| value.updated_at)
                },
                stale: !has_fresh_data && old.is_some_and(|value| !value.quotas.is_empty()),
            },
        );
    }
    *data.write().await = next;
}

fn account_mode(account: &crate::config::ProviderAccount) -> ExecutionMode {
    match &account.proxy {
        Some(proxy) => ExecutionMode::Proxy {
            url: proxy.url.clone(),
            auth_type: (!proxy.username.is_empty() || !proxy.password.is_empty())
                .then(|| "basic".to_string()),
            auth_value: (!proxy.username.is_empty() || !proxy.password.is_empty())
                .then(|| format!("{}:{}", proxy.username, proxy.password)),
        },
        None => ExecutionMode::Local,
    }
}

fn randomized_refresh_secs() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.subsec_nanos() as u64)
        .unwrap_or_default();
    crate::config::MIN_REFRESH_SECS
        + nanos % (crate::config::MAX_REFRESH_SECS - crate::config::MIN_REFRESH_SECS + 1)
}

fn has_quota_warning(quotas: &[UsageQuota], warning_percent: f64) -> bool {
    quotas
        .iter()
        .any(|quota| quota.total > 0.0 && (100.0 - quota.percentage) <= warning_percent)
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_secs())
        .unwrap_or_default()
}

fn mode_kind(mode: &ExecutionMode) -> String {
    match mode {
        ExecutionMode::Local => "local",
        ExecutionMode::Proxy { .. } => "proxy",
        ExecutionMode::Ssh { .. } => "ssh",
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn randomized_refresh_stays_between_sixty_and_one_twenty_seconds() {
        for _ in 0..100 {
            assert!((60..=120).contains(&randomized_refresh_secs()));
        }
    }

    #[test]
    fn warning_uses_remaining_percentage_and_ignores_cash_balance() {
        let quotas = vec![
            UsageQuota::new(
                "每周用量",
                crate::usage::TimeGranularity::Weekly,
                81.0,
                100.0,
                "%",
            ),
            UsageQuota::new(
                "可用余额",
                crate::usage::TimeGranularity::Custom("Balance".to_string()),
                0.0,
                0.0,
                "USD",
            ),
        ];
        assert!(has_quota_warning(&quotas, 20.0));
        assert!(!has_quota_warning(&quotas, 10.0));
    }

    #[test]
    fn account_socks_credentials_are_applied_to_proxy_mode() {
        let account = crate::config::ProviderAccount {
            id: "chatgpt-test".to_string(),
            provider: "chatgpt".to_string(),
            alias: "ChatGPT".to_string(),
            cookie: String::new(),
            access_token: String::new(),
            auth_method: crate::config::AccountAuthMethod::CodexLocal,
            proxy: Some(crate::config::AccountProxy {
                url: "socks5h://127.0.0.1:1080".to_string(),
                username: "proxy-user".to_string(),
                password: "proxy-password".to_string(),
            }),
            warning_percent: None,
        };
        assert_eq!(
            account_mode(&account),
            ExecutionMode::Proxy {
                url: "socks5h://127.0.0.1:1080".to_string(),
                auth_type: Some("basic".to_string()),
                auth_value: Some("proxy-user:proxy-password".to_string()),
            }
        );
    }
}
