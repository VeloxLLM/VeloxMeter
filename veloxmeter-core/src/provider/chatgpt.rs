//! ChatGPT Plus/Pro/Codex usage fetched from ChatGPT's authenticated usage API.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde_json::Value;

use crate::config::{AccountAuthMethod, ProviderAccount};
use crate::error::{ProviderError, Result};
use crate::executor::{execute, FetchConfig};
use crate::usage::{ExecutionMode, TimeGranularity, UsageQuota};

const CHATGPT_SESSION_URL: &str = "https://chatgpt.com/api/auth/session";
const CHATGPT_USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/usage";

pub async fn fetch_account_usage(
    account: &ProviderAccount,
    mode: &ExecutionMode,
) -> Result<Vec<UsageQuota>> {
    let credentials = resolve_credentials(account, mode).await?;
    let mut headers = vec![
        ("Accept".to_string(), "application/json".to_string()),
        ("Origin".to_string(), "https://chatgpt.com".to_string()),
        ("Referer".to_string(), "https://chatgpt.com/".to_string()),
    ];
    if let Some(account_id) = credentials.account_id.as_deref() {
        headers.push(("ChatGPT-Account-Id".to_string(), account_id.to_string()));
    }
    let config = FetchConfig {
        url: CHATGPT_USAGE_URL.to_string(),
        auth_header: Some(format!("Bearer {}", credentials.access_token)),
        cookie: credentials.cookie,
        extra_headers: headers,
        body: None,
        method: "GET".to_string(),
    };
    let body = execute(mode, &config).await?;
    parse_usage(&body)
}

struct ResolvedCredentials {
    access_token: String,
    account_id: Option<String>,
    cookie: Option<String>,
}

async fn resolve_credentials(
    account: &ProviderAccount,
    mode: &ExecutionMode,
) -> Result<ResolvedCredentials> {
    match account.auth_method {
        AccountAuthMethod::AccessToken => {
            let token = normalize_bearer(&account.access_token)?;
            Ok(ResolvedCredentials {
                account_id: account_id_from_jwt(&token),
                access_token: token,
                cookie: None,
            })
        }
        AccountAuthMethod::CodexLocal => {
            let auth = read_codex_auth()?;
            credentials_from_json(&auth, None).ok_or_else(|| {
                ProviderError::MissingCredentials(
                    "本机 Codex 登录文件中没有 ChatGPT Access Token；请先运行 codex login，或改用 Cookie/Access Token"
                        .to_string(),
                )
            })
        }
        AccountAuthMethod::Cookie => {
            if account.cookie.trim().is_empty() {
                return Err(ProviderError::MissingCredentials(
                    "ChatGPT Cookie 不能为空".to_string(),
                ));
            }
            let request = FetchConfig {
                url: CHATGPT_SESSION_URL.to_string(),
                auth_header: None,
                cookie: Some(account.cookie.clone()),
                extra_headers: vec![
                    ("Accept".to_string(), "application/json".to_string()),
                    ("Referer".to_string(), "https://chatgpt.com/".to_string()),
                ],
                body: None,
                method: "GET".to_string(),
            };
            let body = execute(mode, &request).await?;
            let value: Value = serde_json::from_str(&body)?;
            credentials_from_json(&value, Some(account.cookie.clone())).ok_or_else(|| {
                ProviderError::MissingCredentials(
                    "ChatGPT Cookie 无效、已过期，或会话接口没有返回 Access Token；请重新复制 Cookie"
                        .to_string(),
                )
            })
        }
    }
}

fn credentials_from_json(value: &Value, cookie: Option<String>) -> Option<ResolvedCredentials> {
    let access_token = find_string(
        value,
        &[
            &["tokens", "access_token"],
            &["tokens", "accessToken"],
            &["access_token"],
            &["accessToken"],
        ],
    )?;
    let access_token = normalize_bearer(access_token).ok()?;
    let account_id = find_string(
        value,
        &[
            &["tokens", "account_id"],
            &["tokens", "accountId"],
            &["account_id"],
            &["accountId"],
        ],
    )
    .map(str::to_string)
    .or_else(|| account_id_from_jwt(&access_token));
    Some(ResolvedCredentials {
        access_token,
        account_id,
        cookie,
    })
}

fn find_string<'a>(value: &'a Value, paths: &[&[&str]]) -> Option<&'a str> {
    paths.iter().find_map(|path| {
        path.iter()
            .try_fold(value, |current, segment| current.get(segment))?
            .as_str()
            .filter(|text| !text.trim().is_empty())
    })
}

fn normalize_bearer(value: &str) -> Result<String> {
    let value = value.trim();
    let value = value
        .strip_prefix("Bearer ")
        .or_else(|| value.strip_prefix("bearer "))
        .unwrap_or(value)
        .trim();
    if value.is_empty() {
        return Err(ProviderError::MissingCredentials(
            "ChatGPT Access Token 不能为空".to_string(),
        ));
    }
    Ok(value.to_string())
}

fn read_codex_auth() -> Result<Value> {
    let root = std::env::var("CODEX_HOME")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                .ok()
                .map(|value| std::path::PathBuf::from(value).join(".codex"))
        })
        .ok_or_else(|| {
            ProviderError::MissingCredentials("无法定位本机 Codex 配置目录".to_string())
        })?;
    let path = root.join("auth.json");
    let text = std::fs::read_to_string(&path).map_err(|_| {
        ProviderError::MissingCredentials(format!(
            "没有找到 {}；如果 Codex 使用系统凭据库，请改用 Cookie 或 Access Token",
            path.display()
        ))
    })?;
    serde_json::from_str(&text).map_err(ProviderError::from)
}

fn account_id_from_jwt(token: &str) -> Option<String> {
    let payload = token.split('.').nth(1)?;
    let decoded = URL_SAFE_NO_PAD.decode(payload).ok()?;
    let value: Value = serde_json::from_slice(&decoded).ok()?;
    find_string(
        &value,
        &[
            &["https://api.openai.com/auth", "chatgpt_account_id"],
            &["chatgpt_account_id"],
            &["account_id"],
        ],
    )
    .map(str::to_string)
}

fn parse_usage(body: &str) -> Result<Vec<UsageQuota>> {
    let value: Value = serde_json::from_str(body)?;
    let rate_limit = value
        .get("rate_limit")
        .ok_or_else(|| ProviderError::ParseError("ChatGPT 响应中没有 rate_limit".to_string()))?;
    let mut quotas = Vec::new();
    if let Some(window) = rate_limit
        .get("primary_window")
        .filter(|window| window.is_object())
    {
        quotas.push(parse_window(window, 18_000)?);
    }
    if let Some(window) = rate_limit
        .get("secondary_window")
        .filter(|window| window.is_object())
    {
        quotas.push(parse_window(window, 604_800)?);
    }
    if quotas.is_empty() {
        return Err(ProviderError::ParseError(
            "ChatGPT 响应中没有可用的额度窗口".to_string(),
        ));
    }
    Ok(quotas)
}

fn parse_window(window: &Value, fallback_seconds: u64) -> Result<UsageQuota> {
    let used_percent = window
        .get("used_percent")
        .and_then(Value::as_f64)
        .ok_or_else(|| ProviderError::ParseError("额度窗口缺少 used_percent".to_string()))?
        .clamp(0.0, 100.0);
    let window_seconds = window
        .get("limit_window_seconds")
        .and_then(Value::as_u64)
        .unwrap_or(fallback_seconds);
    let (name, granularity) = classify_window(window_seconds);
    Ok(UsageQuota::new(name, granularity, used_percent, 100.0, "%")
        .with_reset_in_secs(reset_in_secs(window)))
}

fn classify_window(window_seconds: u64) -> (&'static str, TimeGranularity) {
    const DAY: u64 = 86_400;
    match window_seconds {
        seconds if (27 * DAY..=32 * DAY).contains(&seconds) => {
            ("每月用量", TimeGranularity::Monthly)
        }
        seconds if (6 * DAY..=8 * DAY).contains(&seconds) => ("每周用量", TimeGranularity::Weekly),
        seconds if (20 * 3_600..=28 * 3_600).contains(&seconds) => {
            ("每日用量", TimeGranularity::Custom("Daily".to_string()))
        }
        seconds => (
            "滚动用量",
            TimeGranularity::Rolling {
                hours: u32::try_from(seconds.div_ceil(3_600).max(1)).unwrap_or(u32::MAX),
            },
        ),
    }
}

fn reset_in_secs(window: &Value) -> Option<u64> {
    if let Some(seconds) = window.get("reset_after_seconds").and_then(Value::as_u64) {
        return Some(seconds);
    }
    let reset_at = window.get("reset_at").and_then(Value::as_u64)?;
    let reset_at = if reset_at > 10_000_000_000 {
        reset_at / 1000
    } else {
        reset_at
    };
    Some(reset_at.saturating_sub(unix_now()))
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_secs())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_primary_and_secondary_windows() {
        let body = r#"{
          "rate_limit": {
            "primary_window": {
              "used_percent": 4.0,
              "reset_after_seconds": 5340,
              "limit_window_seconds": 18000
            },
            "secondary_window": {
              "used_percent": 12.0,
              "reset_after_seconds": 118800,
              "limit_window_seconds": 604800
            }
          }
        }"#;
        let quotas = parse_usage(body).unwrap();
        assert_eq!(quotas.len(), 2);
        assert_eq!(quotas[0].name, "滚动用量");
        assert_eq!(quotas[0].percentage, 4.0);
        assert_eq!(quotas[0].reset_in_secs, Some(5340));
        assert_eq!(quotas[1].name, "每周用量");
        assert_eq!(quotas[1].percentage, 12.0);
    }

    #[test]
    fn extracts_codex_file_credentials_without_exposing_other_fields() {
        let value = serde_json::json!({
            "tokens": {
                "access_token": "token-value",
                "account_id": "account-value",
                "refresh_token": "never-return-this"
            }
        });
        let credentials = credentials_from_json(&value, None).unwrap();
        assert_eq!(credentials.access_token, "token-value");
        assert_eq!(credentials.account_id.as_deref(), Some("account-value"));
    }

    #[test]
    fn bearer_prefix_is_not_duplicated() {
        assert_eq!(normalize_bearer("Bearer abc").unwrap(), "abc");
    }

    #[test]
    fn null_secondary_window_is_ignored() {
        let body = r#"{
          "rate_limit": {
            "primary_window": {"used_percent": 7, "reset_after_seconds": 60},
            "secondary_window": null
          }
        }"#;
        let quotas = parse_usage(body).unwrap();
        assert_eq!(quotas.len(), 1);
        assert!((quotas[0].percentage - 7.0).abs() < f64::EPSILON * 10.0);
    }

    #[test]
    fn classifies_a_weekly_primary_window_by_duration() {
        let body = r#"{
          "rate_limit": {
            "primary_window": {
              "used_percent": 51,
              "reset_after_seconds": 590546,
              "limit_window_seconds": 604800
            }
          }
        }"#;
        let quotas = parse_usage(body).unwrap();
        assert_eq!(quotas.len(), 1);
        assert_eq!(quotas[0].name, "每周用量");
        assert_eq!(quotas[0].granularity, TimeGranularity::Weekly);
    }

    #[test]
    fn classifies_monthly_window_by_duration() {
        let body = r#"{
          "rate_limit": {
            "primary_window": {
              "used_percent": 9,
              "limit_window_seconds": 2592000
            }
          }
        }"#;
        let quotas = parse_usage(body).unwrap();
        assert_eq!(quotas[0].name, "每月用量");
        assert_eq!(quotas[0].granularity, TimeGranularity::Monthly);
    }
}
