//! Zed AI provider: Included Credit + Custom Spending Limit.

use async_trait::async_trait;

use crate::error::{ProviderError, Result};
use crate::fetch;
use crate::provider::UsageProvider;
use crate::usage::{FetchMethod, UsageInfo};

/// Default Zed AI usage API endpoint (overridable via `ZED_URL`).
const DEFAULT_API: &str = "https://api.zed.dev/v1/usage";
const DEFAULT_PAGE: &str = "https://zed.dev/account/usage";

/// Provider for Zed AI. Reports included credit and the custom spending cap.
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

    async fn fetch_usage(&self, method: &FetchMethod) -> Result<Vec<UsageInfo>> {
        match method {
            FetchMethod::Api => {
                // Zed accepts either ZED_TOKEN or ZED_API_KEY.
                let token = std::env::var("ZED_TOKEN")
                    .or_else(|_| std::env::var("ZED_API_KEY"))
                    .map_err(|_| {
                        ProviderError::MissingCredentials(
                            "environment variable `ZED_TOKEN` or `ZED_API_KEY` is not set".to_string(),
                        )
                    })?;
                let auth = format!("Bearer {token}");
                let body = fetch::fetch_via_api(&self.api_url, &auth, &[]).await?;
                parse_api_body(&body)
            }
            FetchMethod::CookieCurl => {
                let cookie = fetch::require_env("ZED_COOKIE")?;
                let url = if std::env::var("ZED_URL").is_ok() {
                    self.api_url.clone()
                } else {
                    self.page_url.clone()
                };
                let body = fetch::fetch_via_cookie_curl(&url, &cookie).await?;
                parse_api_body(&body)
            }
            FetchMethod::Browser => {
                let body = fetch::fetch_via_browser(&self.page_url).await?;
                parse_api_body(&body)
            }
        }
    }
}

/// Parse the Zed AI usage JSON into the two credit metrics.
fn parse_api_body(body: &str) -> Result<Vec<UsageInfo>> {
    let v: serde_json::Value = serde_json::from_str(body).map_err(ProviderError::from)?;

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

    let reset = v
        .get("reset_at")
        .and_then(|x| x.as_str())
        .or_else(|| v.get("resetAt").and_then(|x| x.as_str()))
        .map(|s| format!("Reset: {s}"));

    let credit = UsageInfo::new("Included Credit", credit_used, credit_total);
    let cap = UsageInfo::new("Custom Spending Limit", cap_used, cap_total);

    let credit = match &reset {
        Some(r) => credit.with_detail(r.clone()),
        None => credit,
    };

    Ok(vec![credit, cap])
}
