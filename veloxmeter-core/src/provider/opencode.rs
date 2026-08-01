//! OpenCode Go and Zen usage providers.
//!
//! Fetch strategy is selected per provider. API is the default; Cookie and
//! Browser are explicit alternatives. Browser mode discovers the signed-in
//! OpenCode workspace automatically, so it does not need a user-supplied URL.

use async_trait::async_trait;
use regex::Regex;

use crate::error::{ProviderError, Result};
use crate::fetch;
use crate::provider::{CredentialField, UsageProvider};
use crate::usage::{ExecutionMode, FetchMethod, TimeGranularity, UsageQuota};

#[derive(Clone, Copy)]
enum OpenCodeProduct {
    Go,
    Zen,
}

fn credential_fields(prefix: &str) -> Vec<CredentialField> {
    vec![
        CredentialField {
            key: format!("{prefix}_API_KEY"),
            label: "API Key".to_string(),
            secret: true,
            required: true,
            method: FetchMethod::Api,
        },
        CredentialField {
            key: format!("{prefix}_API_URL"),
            label: "用量 API 地址".to_string(),
            secret: false,
            required: true,
            method: FetchMethod::Api,
        },
        CredentialField {
            key: "OPENCODE_COOKIE".to_string(),
            label: "OpenCode Cookie".to_string(),
            secret: true,
            required: true,
            method: FetchMethod::CookieCurl,
        },
    ]
}

fn env_value(key: &str) -> Result<String> {
    std::env::var(key)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| ProviderError::MissingCredentials(format!("请填写 `{key}`")))
}

macro_rules! opencode_provider {
    ($struct_name:ident, $name:literal, $prefix:literal, $description:literal, $product:expr) => {
        pub struct $struct_name;

        impl $struct_name {
            pub fn new() -> Self {
                Self
            }
        }

        impl Default for $struct_name {
            fn default() -> Self {
                Self::new()
            }
        }

        #[async_trait]
        impl UsageProvider for $struct_name {
            fn name(&self) -> &'static str {
                $name
            }

            fn description(&self) -> &'static str {
                $description
            }

            fn supported_methods(&self) -> Vec<FetchMethod> {
                FetchMethod::ALL.to_vec()
            }

            fn credential_fields(&self) -> Vec<CredentialField> {
                credential_fields($prefix)
            }

            fn supported_modes(&self) -> Vec<ExecutionMode> {
                vec![
                    ExecutionMode::Local,
                    ExecutionMode::Proxy {
                        url: String::new(),
                        auth_type: None,
                        auth_value: None,
                    },
                    ExecutionMode::Ssh {
                        host: String::new(),
                        port: 22,
                        user: String::new(),
                        auth_type: "password".to_string(),
                        auth_value: None,
                    },
                ]
            }

            async fn fetch_usage(
                &self,
                method: &FetchMethod,
                mode: &ExecutionMode,
            ) -> Result<Vec<UsageQuota>> {
                let body = match method {
                    FetchMethod::Api => {
                        let key = env_value(concat!($prefix, "_API_KEY"))?;
                        let url = env_value(concat!($prefix, "_API_URL"))?;
                        fetch::fetch_via_api(&url, &format!("Bearer {key}"), &[], mode).await?
                    }
                    FetchMethod::CookieCurl => {
                        let cookie = env_value("OPENCODE_COOKIE")?;
                        fetch::fetch_opencode_cookie(&cookie, $product.browser_section(), mode)
                            .await?
                    }
                    FetchMethod::Browser => {
                        fetch::fetch_via_opencode_browser($product.browser_section(), mode).await?
                    }
                };
                parse_product($product, &body)
            }
        }
    };
}

impl OpenCodeProduct {
    fn browser_section(self) -> &'static str {
        match self {
            Self::Go => "go",
            Self::Zen => "billing",
        }
    }
}

opencode_provider!(
    OpenCodeGoProvider,
    "opencode_go",
    "OPENCODE_GO",
    "OpenCode Go — 5 小时 / 每周 / 每月用量",
    OpenCodeProduct::Go
);
opencode_provider!(
    OpenCodeZenProvider,
    "opencode_zen",
    "OPENCODE_ZEN",
    "OpenCode Zen — 可用余额",
    OpenCodeProduct::Zen
);

fn parse_product(product: OpenCodeProduct, body: &str) -> Result<Vec<UsageQuota>> {
    match product {
        OpenCodeProduct::Go => parse_go_usage(body),
        OpenCodeProduct::Zen => {
            let balance = parse_zen_balance(body)
                .or_else(|| parse_zen_billing_balance(body))
                .ok_or_else(|| {
                    ProviderError::ParseError("OpenCode Zen 响应中没有找到余额".to_string())
                })?;
            Ok(vec![balance_quota(balance)])
        }
    }
}

pub(crate) async fn fetch_account_cookie_usage(
    provider_name: &str,
    cookie: &str,
    mode: &ExecutionMode,
) -> Result<Vec<UsageQuota>> {
    let product = match provider_name {
        "opencode_go" => OpenCodeProduct::Go,
        "opencode_zen" => OpenCodeProduct::Zen,
        _ => return Err(ProviderError::ParseError("未知 OpenCode 产品".to_string())),
    };
    let body = fetch::fetch_opencode_cookie(cookie, product.browser_section(), mode).await?;
    parse_product(product, &body)
}

#[derive(Debug, Clone, Copy)]
struct UsageWindow {
    percent: f64,
    reset_in_secs: Option<u64>,
}

fn parse_go_usage(text: &str) -> Result<Vec<UsageQuota>> {
    let json = serde_json::from_str::<serde_json::Value>(text).ok();
    let rolling = json
        .as_ref()
        .and_then(|value| find_window(value, &["rollingUsage", "rolling", "rolling_usage"]))
        .or_else(|| parse_js_window(text, "rollingUsage"));
    let weekly = json
        .as_ref()
        .and_then(|value| find_window(value, &["weeklyUsage", "weekly", "weekly_usage"]))
        .or_else(|| parse_js_window(text, "weeklyUsage"));
    let monthly = json
        .as_ref()
        .and_then(|value| find_window(value, &["monthlyUsage", "monthly", "monthly_usage"]))
        .or_else(|| parse_js_window(text, "monthlyUsage"));

    let rolling = rolling.ok_or_else(|| {
        ProviderError::ParseError("OpenCode Go 响应中没有找到 5 小时用量".to_string())
    })?;
    let mut quotas = vec![window_quota(
        "5 小时用量",
        TimeGranularity::Rolling { hours: 5 },
        rolling,
    )];
    if let Some(window) = weekly {
        quotas.push(window_quota("每周用量", TimeGranularity::Weekly, window));
    }
    if let Some(window) = monthly {
        quotas.push(window_quota("每月用量", TimeGranularity::Monthly, window));
    }
    Ok(quotas)
}

fn window_quota(name: &str, granularity: TimeGranularity, window: UsageWindow) -> UsageQuota {
    UsageQuota::new(name, granularity, window.percent, 100.0, "%")
        .with_reset_in_secs(window.reset_in_secs)
}

fn find_window(value: &serde_json::Value, keys: &[&str]) -> Option<UsageWindow> {
    match value {
        serde_json::Value::Object(map) => {
            for key in keys {
                if let Some(found) = map.get(*key).and_then(parse_window_value) {
                    return Some(found);
                }
            }
            map.values().find_map(|child| find_window(child, keys))
        }
        serde_json::Value::Array(values) => {
            values.iter().find_map(|child| find_window(child, keys))
        }
        _ => None,
    }
}

fn parse_window_value(value: &serde_json::Value) -> Option<UsageWindow> {
    let object = value.as_object()?;
    let direct = [
        "usagePercent",
        "usedPercent",
        "percentUsed",
        "percent",
        "usage_percent",
    ]
    .iter()
    .find_map(|key| number(object.get(*key)));
    let mut percent = direct.or_else(|| {
        let used = ["used", "consumed", "usage"]
            .iter()
            .find_map(|key| number(object.get(*key)))?;
        let limit = ["limit", "total", "quota", "max"]
            .iter()
            .find_map(|key| number(object.get(*key)))?;
        (limit > 0.0).then_some(used / limit * 100.0)
    })?;
    if direct.is_some() && (0.0..=1.0).contains(&percent) {
        percent *= 100.0;
    }
    let reset_in_secs = [
        "resetInSec",
        "resetInSeconds",
        "resetSeconds",
        "reset_in_sec",
    ]
    .iter()
    .find_map(|key| number(object.get(*key)))
    .filter(|value| *value >= 0.0)
    .map(|value| value as u64);
    Some(UsageWindow {
        percent: percent.clamp(0.0, 100.0),
        reset_in_secs,
    })
}

fn number(value: Option<&serde_json::Value>) -> Option<f64> {
    value.and_then(|value| {
        value
            .as_f64()
            .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
    })
}

fn parse_js_window(text: &str, key: &str) -> Option<UsageWindow> {
    let blocks = Regex::new(&format!(
        r"{}\s*:\s*(?:\$R\[\d+\]\s*=\s*)?\{{[^}}]*",
        regex::escape(key)
    ))
    .ok()?;
    let percent_pattern =
        Regex::new(r"(?:usagePercent|usedPercent|percentUsed|percent)\s*:\s*([0-9]+(?:\.[0-9]+)?)")
            .ok()?;
    let reset_pattern =
        Regex::new(r"(?:resetInSec|resetInSeconds|resetSeconds)\s*:\s*([0-9]+)").ok()?;

    let window = blocks.find_iter(text).find_map(|candidate| {
        let block = candidate.as_str();
        let mut percent = percent_pattern
            .captures(block)?
            .get(1)?
            .as_str()
            .parse::<f64>()
            .ok()?;
        if (0.0..=1.0).contains(&percent) {
            percent *= 100.0;
        }
        let reset_in_secs = reset_pattern
            .captures(block)
            .and_then(|capture| capture.get(1))
            .and_then(|value| value.as_str().parse::<u64>().ok());
        Some(UsageWindow {
            percent: percent.clamp(0.0, 100.0),
            reset_in_secs,
        })
    });
    window
}

fn parse_zen_balance(text: &str) -> Option<f64> {
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(text) {
        if let Some(balance) = find_explicit_balance(&value) {
            return Some(balance);
        }
    }
    Regex::new(
        r"(?i)(?:current\s+balance|zen\s+balance|当前余额|余额)[^$]{0,120}\$\s*([0-9][0-9,]*(?:\.[0-9]+)?)",
    )
    .ok()?
    .captures(text)?
    .get(1)?
    .as_str()
    .replace(',', "")
    .parse()
    .ok()
}

fn find_explicit_balance(value: &serde_json::Value) -> Option<f64> {
    match value {
        serde_json::Value::Object(map) => {
            for key in [
                "zenBalance",
                "zenCurrentBalance",
                "currentBalance",
                "currentBalanceUsd",
                "balanceUsd",
                "usdBalance",
            ] {
                if let Some(balance) = number(map.get(key)) {
                    return Some(balance);
                }
            }
            map.values().find_map(find_explicit_balance)
        }
        serde_json::Value::Array(values) => values.iter().find_map(find_explicit_balance),
        _ => None,
    }
}

fn parse_zen_billing_balance(text: &str) -> Option<f64> {
    if !text.contains("customerID") && !text.contains("\"customerID\"") {
        return None;
    }
    let raw = Regex::new(
        r#"(?:\"balance\"|balance)\s*:\s*(?:\$R\[\d+\]\s*=\s*)?(-?[0-9]+(?:\.[0-9]+)?)"#,
    )
    .ok()?
    .captures(text)?
    .get(1)?
    .as_str()
    .parse::<f64>()
    .ok()?;
    Some(raw / 100_000_000.0)
}

fn balance_quota(balance: f64) -> UsageQuota {
    UsageQuota::new(
        "可用余额",
        TimeGranularity::Custom("Balance".to_string()),
        balance,
        0.0,
        "USD",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_three_methods_with_api_first() {
        assert_eq!(
            OpenCodeGoProvider::new().supported_methods(),
            FetchMethod::ALL
        );
    }

    #[test]
    fn fields_are_scoped_to_fetch_method() {
        let fields = OpenCodeGoProvider::new().credential_fields();
        assert_eq!(
            fields
                .iter()
                .filter(|field| field.method == FetchMethod::Api)
                .count(),
            2
        );
        assert_eq!(
            fields
                .iter()
                .filter(|field| field.method == FetchMethod::CookieCurl)
                .count(),
            1
        );
        assert_eq!(
            fields
                .iter()
                .filter(|field| field.method == FetchMethod::Browser)
                .count(),
            0
        );
    }

    #[test]
    fn go_and_zen_share_one_cookie_field() {
        let go = OpenCodeGoProvider::new().credential_fields();
        let zen = OpenCodeZenProvider::new().credential_fields();
        let go_cookie = go
            .iter()
            .find(|field| field.method == FetchMethod::CookieCurl)
            .unwrap();
        let zen_cookie = zen
            .iter()
            .find(|field| field.method == FetchMethod::CookieCurl)
            .unwrap();
        assert_eq!(go_cookie.key, "OPENCODE_COOKIE");
        assert_eq!(go_cookie.key, zen_cookie.key);
    }

    #[test]
    fn parses_go_server_payload() {
        let body = r#"rollingUsage:{status:\"ok\",resetInSec:5944,usagePercent:17},weeklyUsage:{resetInSec:86400,usagePercent:25},monthlyUsage:{resetInSec:200000,usagePercent:40}"#;
        let quotas = parse_go_usage(body).unwrap();
        assert_eq!(quotas.len(), 3);
        assert_eq!(quotas[0].percentage, 17.0);
        assert_eq!(quotas[0].reset_in_secs, Some(5944));
    }

    #[test]
    fn skips_monthly_summary_value_before_the_real_usage_window() {
        let body = r#"monthlyUsage:0,timeMonthlyUsageUpdated:new Date(\"2026-07-31T14:31:01.000Z\"),rollingUsage:{resetInSec:5378,usagePercent:4},weeklyUsage:{resetInSec:120988,usagePercent:4},monthlyUsage:{resetInSec:2589197,usagePercent:2}"#;
        let quotas = parse_go_usage(body).unwrap();
        assert_eq!(quotas.len(), 3);
        assert_eq!(quotas[2].name, "每月用量");
        assert_eq!(quotas[2].percentage, 2.0);
        assert_eq!(quotas[2].reset_in_secs, Some(2_589_197));
    }

    #[test]
    fn parses_fractional_json_percent() {
        let body = r#"{"usage":{"rollingUsage":{"usagePercent":0.25,"resetInSec":600}}}"#;
        let quotas = parse_go_usage(body).unwrap();
        assert_eq!(quotas[0].percentage, 25.0);
    }

    #[test]
    fn parses_zen_raw_billing_balance() {
        let body = r#"{"customerID":"cus_123","balance":1250000000}"#;
        assert_eq!(parse_zen_billing_balance(body), Some(12.5));
    }
}
