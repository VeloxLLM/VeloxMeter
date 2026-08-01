//! Fetch strategy helpers shared by all providers.
//!
//! Each function implements one of the [`FetchMethod`](crate::usage::FetchMethod)
//! strategies on top of the [`executor`] module, which decides *where* the
//! request physically runs (Local / Proxy / Ssh).

use crate::error::{ProviderError, Result};
use crate::executor::{execute, FetchConfig};
use crate::usage::ExecutionMode;

/// Perform a REST API call with a bearer/`Authorization` header.
///
/// The executor uses a blocking client, so this function is synchronous;
/// callers should wrap it with `tokio::task::spawn_blocking` in async contexts.
pub fn fetch_via_api(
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
    };
    execute(mode, &cfg)
}

/// Perform an HTTP request carrying cookies, scraping the usage page.
pub fn fetch_via_cookie_curl(url: &str, cookie: &str, mode: &ExecutionMode) -> Result<String> {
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
    };
    execute(mode, &cfg)
}

/// Browser automation strategy.
///
/// A full headless browser integration is out of scope for the current build;
/// this helper opens the system browser and reports that the user must copy
/// the data, or — when a driver/automation tool is configured — would extract
/// it. It is provided so the `Browser` fetch method exists end-to-end and can
/// be upgraded later without touching the provider trait.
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
