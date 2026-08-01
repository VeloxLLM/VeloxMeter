//! OpenCode Go provider: 5-Hour quota + Monthly quota.

use async_trait::async_trait;

use crate::error::{ProviderError, Result};
use crate::fetch;
use crate::provider::UsageProvider;
use crate::usage::{FetchMethod, UsageInfo};

/// Default OpenCode Go usage API endpoint (overridable via `OPENCODE_URL`).
const DEFAULT_API: &str = "https://api.opencode.ai/v1/usage";
const DEFAULT_PAGE: &str = "https://opencode.ai/account/usage";

/// Provider for OpenCode Go. Reports the rolling 5-hour and monthly quotas.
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
        "OpenCode Go — 5-Hour & Monthly subscription quota"
    }

    fn supported_methods(&self) -> Vec<FetchMethod> {
        vec![FetchMethod::Api, FetchMethod::CookieCurl]
    }

    async fn fetch_usage(&self, method: &FetchMethod) -> Result<Vec<UsageInfo>> {
        match method {
            FetchMethod::Api => {
                let key = fetch::require_env("OPENCODE_API_KEY")?;
                let auth = format!("Bearer {key}");
                let body = fetch::fetch_via_api(&self.api_url, &auth, &[]).await?;
                parse_api_body(&body)
            }
            FetchMethod::CookieCurl => {
                let cookie = fetch::require_env("OPENCODE_COOKIE")?;
                let url = if std::env::var("OPENCODE_URL").is_ok() {
                    self.api_url.clone()
                } else {
                    self.page_url.clone()
                };
                let body = fetch::fetch_via_cookie_curl(&url, &cookie).await?;
                parse_api_body(&body)
            }
            FetchMethod::Browser => {
                let body = fetch::fetch_via_browser(&self.page_url).await?;
                // Browser automation currently requires manual copy; surface the page text.
                parse_api_body(&body)
            }
        }
    }
}

/// Parse the OpenCode Go usage JSON into the two quota metrics.
fn parse_api_body(body: &str) -> Result<Vec<UsageInfo>> {
    let v: serde_json::Value = serde_json::from_str(body).map_err(ProviderError::from)?;

    let five_used = v
        .get("five_hour_used")
        .and_then(|x| x.as_f64())
        .or_else(|| v.get("fiveHourUsed").and_then(|x| x.as_f64()))
        .unwrap_or(0.0);
    let five_total = v
        .get("five_hour_limit")
        .and_then(|x| x.as_f64())
        .or_else(|| v.get("fiveHourLimit").and_then(|x| x.as_f64()))
        .unwrap_or(0.0);

    let month_used = v
        .get("monthly_used")
        .and_then(|x| x.as_f64())
        .or_else(|| v.get("monthlyUsed").and_then(|x| x.as_f64()))
        .unwrap_or(0.0);
    let month_total = v
        .get("monthly_limit")
        .and_then(|x| x.as_f64())
        .or_else(|| v.get("monthlyLimit").and_then(|x| x.as_f64()))
        .unwrap_or(0.0);

    let reset = v
        .get("reset_at")
        .and_then(|x| x.as_str())
        .map(|s| format!("Reset: {s}"))
        .or_else(|| {
            v.get("resetAt")
                .and_then(|x| x.as_str())
                .map(|s| format!("Reset: {s}"))
        });

    let five = UsageInfo::new("5-Hour Quota", five_used, five_total);
    let monthly = UsageInfo::new("Monthly Quota", month_used, month_total);

    let five = match &reset {
        Some(r) => five.with_detail(r.clone()),
        None => five,
    };

    Ok(vec![five, monthly])
}
