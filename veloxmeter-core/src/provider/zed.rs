//! Zed AI provider: fine-grained quotas per type × time granularity.

use async_trait::async_trait;

use crate::error::{ProviderError, Result};
use crate::fetch;
use crate::provider::UsageProvider;
use crate::usage::{ExecutionMode, FetchMethod, TimeGranularity, UsageQuota};

/// Default Zed AI usage API endpoint (overridable via `ZED_URL`).
const DEFAULT_API: &str = "https://api.zed.dev/v1/usage";
const DEFAULT_PAGE: &str = "https://zed.dev/account/usage";

/// Provider for Zed AI. Reports Included Credit and Custom Spending Limit,
/// broken down per model when available.
pub struct ZedAiProvider {
    api_url: String,
    page_url: String,
}

impl ZedAiProvider {
    pub fn new() -> Self {
        Self {
            api_url: std::env::var("ZED_URL").unwrap_or_else(|_| DEFAULT_API.to_string()),
            page_url: std::env::var("ZED_PAGE_URL").unwrap_or_else(|_| DEFAULT_PAGE.to_string()),
        }
    }
}

impl Default for ZedAiProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl UsageProvider for ZedAiProvider {
    fn name(&self) -> &'static str {
        "zed_ai"
    }

    fn description(&self) -> &'static str {
        "Zed AI — Included Credit & Custom Spending Limit"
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
                let token = std::env::var("ZED_TOKEN")
                    .or_else(|_| std::env::var("ZED_API_KEY"))
                    .map_err(|_| {
                        ProviderError::MissingCredentials(
                            "environment variable `ZED_TOKEN` or `ZED_API_KEY` is not set".to_string(),
                        )
                    })?;
                let auth = format!("Bearer {token}");
                fetch::fetch_via_api(&self.api_url, &auth, &[], mode)?
            }
            FetchMethod::CookieCurl => {
                let cookie = fetch::require_env("ZED_COOKIE")?;
                let url = if std::env::var("ZED_URL").is_ok() {
                    self.api_url.clone()
                } else {
                    self.page_url.clone()
                };
                fetch::fetch_via_cookie_curl(&url, &cookie, mode)?
            }
            FetchMethod::Browser => fetch::fetch_via_browser(&self.page_url).await?,
        };
        parse_api_body(&body)
    }
}

/// Parse the Zed AI usage JSON into fine-grained quotas.
fn parse_api_body(body: &str) -> Result<Vec<UsageQuota>> {
    let v: serde_json::Value = serde_json::from_str(body).map_err(ProviderError::from)?;

    let mut quotas = Vec::new();

    // Per-model breakdown when present.
    if let Some(models) = v.get("models").and_then(|x| x.as_array()) {
        for m in models {
            let name = m.get("name").and_then(|x| x.as_str()).unwrap_or("Model");
            let used = m.get("used").and_then(|x| x.as_f64()).unwrap_or(0.0);
            let total = m.get("limit").and_then(|x| x.as_f64()).unwrap_or(0.0);
            quotas.push(UsageQuota::new(
                name,
                TimeGranularity::Monthly,
                used,
                total,
                "USD",
            ));
        }
    }

    // Included credit.
    let credit_total = v
        .get("included_credit")
        .and_then(|x| x.as_f64())
        .or_else(|| v.get("includedCredit").and_then(|x| x.as_f64()))
        .unwrap_or(0.0);
    let credit_used = v
        .get("included_credit_used")
        .and_then(|x| x.as_f64())
        .or_else(|| v.get("includedCreditUsed").and_then(|x| x.as_f64()))
        .unwrap_or(0.0);
    quotas.push(UsageQuota::new(
        "Included Credit",
        TimeGranularity::Monthly,
        credit_used,
        credit_total,
        "USD",
    ));

    // Custom spending limit.
    let cap_total = v
        .get("spending_limit")
        .and_then(|x| x.as_f64())
        .or_else(|| v.get("spendingLimit").and_then(|x| x.as_f64()))
        .unwrap_or(0.0);
    let cap_used = v
        .get("spending_used")
        .and_then(|x| x.as_f64())
        .or_else(|| v.get("spendingUsed").and_then(|x| x.as_f64()))
        .unwrap_or(0.0);
    quotas.push(UsageQuota::new(
        "Custom Spending Limit",
        TimeGranularity::Monthly,
        cap_used,
        cap_total,
        "USD",
    ));

    Ok(quotas)
}
