//! Usage cache with background auto-refresh.
//!
//! The cache stores the latest per-provider usage snapshot. The HTTP API
//! serves from the cache (not live queries); a background task refreshes the
//! cache every `refresh_interval_secs` (default 300s = 5 min). A manual
//! refresh can be triggered at any time.

use std::collections::HashMap;
use std::sync::Arc;

use serde::Serialize;
use tokio::sync::{Notify, RwLock};

use crate::config::AppConfig;
use crate::provider::all_providers;
use crate::usage::{ExecutionMode, FetchMethod, UsageQuota};

/// One provider's cached usage result.
#[derive(Debug, Clone, Serialize)]
pub struct ProviderUsage {
    pub name: String,
    pub description: String,
    pub method: String,
    pub mode: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub quotas: Vec<UsageQuota>,
}

/// Shared cache of all provider usage snapshots.
pub struct UsageCache {
    data: Arc<RwLock<HashMap<String, ProviderUsage>>>,
    config: Arc<RwLock<AppConfig>>,
    /// Signals the background loop to wake (manual refresh or interval change).
    notify: Arc<Notify>,
    /// Handle of the running background task (so we can abort + restart).
    task: Arc<RwLock<Option<tokio::task::JoinHandle<()>>>>,
}

impl UsageCache {
    /// Create a cache with the given config and start the background refresher.
    pub fn new(config: AppConfig) -> Arc<Self> {
        let cache = Arc::new(Self {
            data: Arc::new(RwLock::new(HashMap::new())),
            config: Arc::new(RwLock::new(config)),
            notify: Arc::new(Notify::new()),
            task: Arc::new(RwLock::new(None)),
        });
        cache.spawn_background();
        cache
    }

    /// Read a clone of the cached data.
    pub async fn snapshot(&self) -> Vec<ProviderUsage> {
        let data = self.data.read().await;
        data.values().cloned().collect()
    }

    /// Read the cached data for a single provider.
    pub async fn snapshot_one(&self, name: &str) -> Option<ProviderUsage> {
        let data = self.data.read().await;
        data.get(name).cloned()
    }

    /// Update the refresh interval and restart the background loop.
    pub async fn set_interval(&self, secs: u64) {
        {
            let mut cfg = self.config.write().await;
            cfg.refresh_interval_secs = secs;
            let _ = cfg.save();
        }
        self.abort_background().await;
        self.spawn_background();
    }

    /// Replace the whole config and restart the background loop.
    pub async fn set_config(&self, config: AppConfig) {
        {
            let mut cfg = self.config.write().await;
            *cfg = config.clone();
            let _ = cfg.save();
        }
        config.apply_to_env();
        self.abort_background().await;
        self.spawn_background();
        self.trigger_refresh();
    }

    /// Return a clone of the current config.
    pub async fn config(&self) -> AppConfig {
        self.config.read().await.clone()
    }

    /// Trigger an immediate refresh (wakes the background loop).
    pub fn trigger_refresh(&self) {
        self.notify.notify_one();
    }

    /// Run a full refresh pass and update the cache.
    pub async fn refresh_all(&self) {
        let mode = {
            let cfg = self.config.read().await;
            cfg.execution_mode.clone()
        };
        let providers = all_providers();
        let mut handles = vec![];
        for p in providers {
            let mode = mode.clone();
            let handle = tokio::spawn(async move {
                let methods = p.supported_methods();
                let method = methods.first().copied().unwrap_or(FetchMethod::Api);
                let result = p.fetch_usage(&method, &mode).await;
                (p.name().to_string(), p.description().to_string(), method, result)
            });
            handles.push(handle);
        }

        let mut data = self.data.write().await;
        for h in handles {
            if let Ok((name, desc, method, result)) = h.await {
                match result {
                    Ok(quotas) => {
                        data.insert(
                            name.clone(),
                            ProviderUsage {
                                name,
                                description: desc,
                                method: method.as_str().to_string(),
                                mode: mode_kind(&mode),
                                error: None,
                                quotas,
                            },
                        );
                    }
                    Err(e) => {
                        data.insert(
                            name.clone(),
                            ProviderUsage {
                                name,
                                description: desc,
                                method: method.as_str().to_string(),
                                mode: mode_kind(&mode),
                                error: Some(e.to_string()),
                                quotas: vec![],
                            },
                        );
                    }
                }
            }
        }
    }

    /// Abort the running background task.
    async fn abort_background(&self) {
        let mut task = self.task.write().await;
        if let Some(t) = task.take() {
            t.abort();
        }
    }

    /// (Re)start the background loop.
    fn spawn_background(&self) {
        let notify = Arc::clone(&self.notify);
        let config = Arc::clone(&self.config);
        let data = Arc::clone(&self.data);
        let handle = tokio::spawn(async move {
            loop {
                let interval = {
                    let cfg = config.read().await;
                    cfg.refresh_interval_secs
                };
                // Wait for either the interval or an explicit wake.
                tokio::select! {
                    _ = tokio::time::sleep(std::time::Duration::from_secs(interval)) => {}
                    _ = notify.notified() => {}
                }
                // Refresh using shared fields directly.
                refresh_into(&config, &data).await;
            }
        });
        // Replace any previous task handle.
        let mut task = self.task.blocking_write();
        *task = Some(handle);
    }
}

/// Run a full refresh pass and write results into `data`, reading mode from `config`.
async fn refresh_into(
    config: &Arc<RwLock<AppConfig>>,
    data: &Arc<RwLock<HashMap<String, ProviderUsage>>>,
) {
    let mode = {
        let cfg = config.read().await;
        cfg.execution_mode.clone()
    };
    let providers = all_providers();
    let mut handles = vec![];
    for p in providers {
        let mode = mode.clone();
        let handle = tokio::spawn(async move {
            let methods = p.supported_methods();
            let method = methods.first().copied().unwrap_or(FetchMethod::Api);
            let result = p.fetch_usage(&method, &mode).await;
            (p.name().to_string(), p.description().to_string(), method, result)
        });
        handles.push(handle);
    }

    let mut data = data.write().await;
    for h in handles {
        if let Ok((name, desc, method, result)) = h.await {
            match result {
                Ok(quotas) => {
                    data.insert(
                        name.clone(),
                        ProviderUsage {
                            name,
                            description: desc,
                            method: method.as_str().to_string(),
                            mode: mode_kind(&mode),
                            error: None,
                            quotas,
                        },
                    );
                }
                Err(e) => {
                    data.insert(
                        name.clone(),
                        ProviderUsage {
                            name,
                            description: desc,
                            method: method.as_str().to_string(),
                            mode: mode_kind(&mode),
                            error: Some(e.to_string()),
                            quotas: vec![],
                        },
                    );
                }
            }
        }
    }
}

/// Map an [`ExecutionMode`] to its kind string for API output.
fn mode_kind(mode: &ExecutionMode) -> String {
    match mode {
        ExecutionMode::Local => "local".to_string(),
        ExecutionMode::Proxy { .. } => "proxy".to_string(),
        ExecutionMode::Ssh { .. } => "ssh".to_string(),
    }
}
