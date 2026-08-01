//! OpenCode Go provider: fine-grained quotas per model × time granularity.

use async_trait::async_trait;

use crate::error::{ProviderError, Result};
use crate::fetch;
use crate::provider::UsageProvider;
use crate::usage::{ExecutionMode, FetchMethod, TimeGranularity, UsageQuota};

/// Default OpenCode Go usage API endpoint (overridable via `OPENCODE_URL`).
const DEFAULT_API: &str = "https://api.opencode.ai/v1/usage";
const DEFAULT_PAGE: &str = "https://opencode.ai/account/usage";

/// Provider for OpenCode Go. Reports rolling 5h, weekly and monthly quotas
/// broken down per model (GPT-4 Turbo, Claude 3.5, ...).
pub struct OpenCodeGoProvider {
    api_url: String,
    page_url: String,
}

impl OpenCodeGoProvider {
    pub fn new() -> Self {
        Self {
            api_url: std::env::var("OPENCODE_URL").unwrap_or_else(|_| DEFAULT_API.to_string()),
            page_url: std::env::var("OPENCODE_PAGE_URL")
                .unwrap_or_else(|_| DEFAULT_PAGE.to_string()),
        }
    }
}

impl Default for OpenCodeGoProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl UsageProvider for OpenCodeGoProvider {
    fn name(&self) -> &'static str {
        "opencode_go"
    }

    fn description(&self) -> &'static str {
        "OpenCode Go — per-model 5h Rolling / Weekly / Monthly quotas"
    }

    fn supported_methods(&self) -> Vec<FetchMethod> {
        vec![FetchMethod::Api, FetchMethod::CookieCurl]
    }

    async fn fetch_usage(
        &self,
        method: &FetchMethod,
        mode: &ExecutionMode,
    ) -> Result<Vec<UsageQuota>> {
        let body = match method {
            FetchMethod::Api => {
                let key = fetch::require_env("OPENCODE_API_KEY")?;
                let auth = format!("Bearer {key}");
                fetch::fetch_via_api(&self.api_url, &auth, &[], mode)?
            }
            FetchMethod::CookieCurl => {
                let cookie = fetch::require_env("OPENCODE_COOKIE")?;
                let url = if std::env::var("OPENCODE_URL").is_ok() {
                    self.api_url.clone()
                } else {
                    self.page_url.clone()
                };
                fetch::fetch_via_cookie_curl(&url, &cookie, mode)?
            }
            FetchMethod::Browser => {
                let body = fetch::fetch_via_browser(&self.page_url).await?;
                body
            }
        };
        parse_api_body(&body)
    }
}

/// Parse the OpenCode Go usage JSON into fine-grained per-model quotas.
fn parse_api_body(body: &str) -> Result<Vec<UsageQuota>> {
    let v: serde_json::Value = serde_json::from_str(body).map_err(ProviderError::from)?;

    let models = ["GPT-4 Turbo", "Claude 3.5", "GPT-4o", "Claude 3 Opus"];
    let mut quotas = Vec::new();

    for model in models {
        let mkey = model.replace(' ', "").to_lowercase(); // "gpt-4turbo"
        let five = read_quota(&v, &format!("{mkey}_five_hour"), &format!("{mkey}_five_hour_limit"));
        let weekly = read_quota(&v, &format!("{mkey}_weekly"), &format!("{mkey}_weekly_limit"));
        let monthly = read_quota(&v, &format!("{mkey}_monthly"), &format!("{mkey}_monthly_limit"));

        if let Some((used, total)) = five {
            quotas.push(UsageQuota::new(
                model,
                TimeGranularity::Rolling { hours: 5 },
                used,
                total,
                "USD",
            ));
        }
        if let Some((used, total)) = weekly {
            quotas.push(UsageQuota::new(
                model,
                TimeGranularity::Weekly,
                used,
                total,
                "USD",
            ));
        }
        if let Some((used, total)) = monthly {
            quotas.push(UsageQuota::new(
                model,
                TimeGranularity::Monthly,
                used,
                total,
                "USD",
            ));
        }
    }

    Ok(quotas)
}

/// Read a (used, total) pair from the JSON document, tolerant to snake/camel.
fn read_quota(v: &serde_json::Value, used_key: &str, total_key: &str) -> Option<(f64, f64)> {
    let used = v
        .get(used_key)
        .and_then(|x| x.as_f64())
        .or_else(|| camel(v, used_key))?;
    let total = v
        .get(total_key)
        .and_then(|x| x.as_f64())
        .or_else(|| camel(v, total_key))
        .unwrap_or(0.0);
    Some((used, total))
}

fn camel(v: &serde_json::Value, snake: &str) -> Option<f64> {
    let c: String = snake
        .split('_')
        .enumerate()
        .map(|(i, p)| {
            if i == 0 {
                p.to_string()
            } else {
                let mut c = p.chars();
                match c.next() {
                    Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                    None => String::new(),
                }
            }
        })
        .collect();
    v.get(&c).and_then(|x| x.as_f64())
}
