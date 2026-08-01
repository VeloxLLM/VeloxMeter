//! Fetch strategy helpers shared by all providers.
//!
//! Each function implements one of the [`FetchMethod`](crate::usage::FetchMethod)
//! strategies. Providers build on top of these to actually parse the responses.

use std::collections::HashMap;

use crate::error::{ProviderError, Result};

/// Perform a REST API call with a bearer/`Authorization` header.
///
/// `auth_header` is the full header value, e.g. `Bearer <token>` or `Key <key>`.
pub async fn fetch_via_api(
    url: &str,
    auth_header: &str,
    extra_headers: &[(&str, &str)],
) -> Result<String> {
    let client = reqwest::Client::new();
    let mut req = client
        .get(url)
        .header(reqwest::header::AUTHORIZATION, auth_header)
        .header(reqwest::header::USER_AGENT, "VeloxMeter/0.1");
    for (k, v) in extra_headers {
        req = req.header(*k, *v);
    }
    let resp = req.send().await?;
    let status = resp.status();
    let body = resp.text().await?;
    if !status.is_success() {
        return Err(ProviderError::ApiError(format!(
            "GET {url} -> {status}: {body}"
        )));
    }
    Ok(body)
}

/// Perform an HTTP request carrying cookies, scraping the usage page.
///
/// `cookie` is the raw `Cookie` header value; `url` is the target page.
pub async fn fetch_via_cookie_curl(url: &str, cookie: &str) -> Result<String> {
    if cookie.trim().is_empty() {
        return Err(ProviderError::MissingCredentials(
            "cookie is empty".to_string(),
        ));
    }
    let client = reqwest::Client::new();
    let resp = client
        .get(url)
        .header(reqwest::header::COOKIE, cookie)
        .header(reqwest::header::USER_AGENT, "VeloxMeter/0.1")
        .send()
        .await?;
    let status = resp.status();
    let body = resp.text().await?;
    if !status.is_success() {
        return Err(ProviderError::ApiError(format!(
            "GET {url} -> {status}: {body}"
        )));
    }
    Ok(body)
}

/// Browser automation strategy.
///
/// A full headless browser integration is out of scope for the current build;
/// this helper opens the system browser and reports that the user must copy
/// the data, or—when a driver/automation tool is configured—would extract it.
/// It is provided so the `Browser` fetch method exists end-to-end and can be
/// upgraded later without touching the provider trait.
pub async fn fetch_via_browser(url: &str) -> Result<String> {
    #[cfg(target_os = "windows")]
    let opener = "cmd";
    #[cfg(target_os = "windows")]
    let args = ["/C", "start", url];

    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(target_os = "macos")]
    let args = [url];

    #[cfg(target_os = "linux")]
    let opener = "xdg-open";
    #[cfg(target_os = "linux")]
    let args = [url];

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = url;
        return Err(ProviderError::BrowserError(
            "unsupported platform for browser automation".to_string(),
        ));
    }

    #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
    {
        match std::process::Command::new(opener).args(args).spawn() {
            Ok(_) => Err(ProviderError::BrowserError(
                "browser automation requires manual copy: open the page and paste usage data"
                    .to_string(),
            )),
            Err(e) => Err(ProviderError::BrowserError(e.to_string())),
        }
    }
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

/// Minimal JSON value extractor: pull `key` out of a flat object map.
///
/// Used by providers when the API returns a small JSON document and we only
/// need a couple of numeric fields without a full serde struct.
pub fn extract_json_number(map: &HashMap<String, serde_json::Value>, key: &str) -> Option<f64> {
    map.get(key).and_then(|v| v.as_f64())
}
