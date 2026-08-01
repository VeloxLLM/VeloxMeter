//! Fetch strategy helpers shared by all providers.
//!
//! Each function implements one of the [`FetchMethod`](crate::usage::FetchMethod)
//! strategies on top of the [`executor`] module, which decides *where* the
//! request physically runs (Local / Proxy / Ssh).

use crate::error::{ProviderError, Result};
use crate::executor::{execute, FetchConfig};
use crate::usage::ExecutionMode;
use regex::Regex;
use reqwest::header::{ACCEPT, COOKIE, LOCATION};

mod browser;

/// Perform a REST API call with a bearer/`Authorization` header.
///
/// The executor uses a blocking client, so this function is synchronous;
/// callers should wrap it with `tokio::task::spawn_blocking` in async contexts.
pub async fn fetch_via_api(
    url: &str,
    auth_header: &str,
    extra_headers: &[(&str, &str)],
    mode: &ExecutionMode,
) -> Result<String> {
    let headers = extra_headers
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let cfg = FetchConfig {
        url: url.to_string(),
        auth_header: Some(auth_header.to_string()),
        cookie: None,
        extra_headers: headers,
        body: None,
        method: "GET".to_string(),
    };
    execute(mode, &cfg).await
}

/// Perform an HTTP request carrying cookies, scraping the usage page.
pub async fn fetch_via_cookie_curl(
    url: &str,
    cookie: &str,
    mode: &ExecutionMode,
) -> Result<String> {
    if cookie.trim().is_empty() {
        return Err(ProviderError::MissingCredentials(
            "cookie is empty".to_string(),
        ));
    }
    let cfg = FetchConfig {
        url: url.to_string(),
        auth_header: None,
        cookie: Some(cookie.to_string()),
        extra_headers: vec![],
        body: None,
        method: "GET".to_string(),
    };
    execute(mode, &cfg).await
}

const OPENCODE_AUTH_URL: &str = "https://opencode.ai/auth";

/// Use an OpenCode session Cookie to discover the signed-in workspace and
/// load its Go or Zen dashboard. The Cookie is attached only to opencode.ai.
pub async fn fetch_opencode_cookie(
    cookie: &str,
    section: &str,
    mode: &ExecutionMode,
) -> Result<String> {
    if cookie.trim().is_empty() {
        return Err(ProviderError::MissingCredentials(
            "OpenCode Cookie 不能为空".to_string(),
        ));
    }
    if !matches!(mode, ExecutionMode::Local) {
        return Err(ProviderError::ApiError(
            "OpenCode Cookie 方式目前只能在 Local 模式运行".to_string(),
        ));
    }
    if !matches!(section, "go" | "billing") {
        return Err(ProviderError::ApiError(
            "不支持的 OpenCode 页面".to_string(),
        ));
    }

    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(ProviderError::from)?;
    let (landing_url, landing_body) = get_opencode_page(&client, OPENCODE_AUTH_URL, cookie).await?;
    let workspace = workspace_from_url(&landing_url)
        .or_else(|| workspace_from_html(&landing_body))
        .ok_or_else(|| {
            if landing_url.path().starts_with("/auth")
                || landing_url.host_str() != Some("opencode.ai")
            {
                ProviderError::MissingCredentials(
                    "OpenCode Cookie 无效或已过期，请从 Chrome 重新复制原始 Cookie".to_string(),
                )
            } else {
                ProviderError::ParseError(
                    "登录成功，但没有找到 OpenCode workspace，请确认账号已创建 workspace"
                        .to_string(),
                )
            }
        })?;
    let target = format!("https://opencode.ai/workspace/{workspace}/{section}");
    let (_, body) = get_opencode_page(&client, &target, cookie).await?;
    Ok(body)
}

async fn get_opencode_page(
    client: &reqwest::Client,
    start_url: &str,
    cookie: &str,
) -> Result<(reqwest::Url, String)> {
    let mut url = reqwest::Url::parse(start_url)
        .map_err(|error| ProviderError::ApiError(error.to_string()))?;
    for _ in 0..10 {
        let host = url.host_str().unwrap_or_default();
        if url.scheme() != "https" || !(host == "opencode.ai" || host.ends_with(".opencode.ai")) {
            return Err(ProviderError::ApiError(
                "OpenCode 请求被重定向到非 opencode.ai 域名，已停止".to_string(),
            ));
        }
        let response = client
            .get(url.clone())
            .header(COOKIE, cookie)
            .header(ACCEPT, "text/html,application/json")
            .send()
            .await
            .map_err(ProviderError::from)?;
        if response.status().is_redirection() {
            let location = response
                .headers()
                .get(LOCATION)
                .and_then(|value| value.to_str().ok())
                .ok_or_else(|| ProviderError::ApiError("重定向缺少 Location".to_string()))?;
            url = url
                .join(location)
                .map_err(|error| ProviderError::ApiError(error.to_string()))?;
            continue;
        }
        let response = response.error_for_status().map_err(ProviderError::from)?;
        let final_url = response.url().clone();
        let body = response.text().await.map_err(ProviderError::from)?;
        return Ok((final_url, body));
    }
    Err(ProviderError::ApiError(
        "OpenCode 页面重定向次数过多".to_string(),
    ))
}

fn workspace_from_url(url: &reqwest::Url) -> Option<String> {
    let mut segments = url.path_segments()?;
    (segments.next()? == "workspace")
        .then(|| segments.next().map(str::to_string))
        .flatten()
}

fn workspace_from_html(html: &str) -> Option<String> {
    Regex::new(r#"/workspace/([A-Za-z0-9_-]+)"#)
        .ok()?
        .captures(html)?
        .get(1)
        .map(|value| value.as_str().to_string())
}

/// Execute an authenticated web request used by provider dashboards.
pub async fn fetch_web(
    url: &str,
    cookie: &str,
    method: &str,
    headers: Vec<(String, String)>,
    body: Option<String>,
    mode: &ExecutionMode,
) -> Result<String> {
    if cookie.trim().is_empty() {
        return Err(ProviderError::MissingCredentials(
            "cookie is empty".to_string(),
        ));
    }
    let cfg = FetchConfig {
        url: url.to_string(),
        auth_header: None,
        cookie: Some(cookie.to_string()),
        extra_headers: headers,
        body,
        method: method.to_string(),
    };
    execute(mode, &cfg).await
}

/// Read an OpenCode dashboard from Chrome's signed-in `opencode.ai` session.
/// No URL or Cookie value is supplied by the user or exported from Chrome.
pub async fn fetch_via_opencode_browser(section: &str, mode: &ExecutionMode) -> Result<String> {
    if !matches!(mode, ExecutionMode::Local) {
        return Err(ProviderError::BrowserError(
            "浏览器方式只能在 Local 模式运行".to_string(),
        ));
    }
    browser::fetch_opencode_dashboard(section).await
}

/// Read an environment variable, returning [`ProviderError::MissingCredentials`]
/// with a helpful message when it is absent or empty.
pub fn require_env(key: &str) -> Result<String> {
    match std::env::var(key) {
        Ok(v) if !v.trim().is_empty() => Ok(v),
        _ => Err(ProviderError::MissingCredentials(format!(
            "environment variable `{key}` is not set"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_workspace_from_console_url_or_html() {
        let url = reqwest::Url::parse("https://opencode.ai/workspace/ws_123/go").unwrap();
        assert_eq!(workspace_from_url(&url).as_deref(), Some("ws_123"));
        assert_eq!(
            workspace_from_html(r#"<a href="/workspace/ws_456">OpenCode</a>"#).as_deref(),
            Some("ws_456")
        );
    }
}
