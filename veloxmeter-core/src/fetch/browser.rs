//! Dedicated Chrome integration for authenticated browser fetches.
//!
//! VeloxMeter never reads the user's default Chrome cookie database. It
//! launches a separate Chrome profile and evaluates `fetch()` inside the
//! opencode.ai page, so cookies remain inside Chrome.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

use crate::config::AppConfig;
use crate::error::{ProviderError, Result};

const DEVTOOLS_FILE: &str = "DevToolsActivePort";
const START_TIMEOUT: Duration = Duration::from_secs(20);
const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);
const OPENCODE_CONSOLE_URL: &str = "https://opencode.ai";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DebugTarget {
    #[serde(default)]
    url: String,
    web_socket_debugger_url: Option<String>,
}

pub async fn fetch_opencode_dashboard(_section: &str) -> Result<String> {
    fetch_in_dedicated_chrome(OPENCODE_CONSOLE_URL).await
}

async fn fetch_in_dedicated_chrome(url: &str) -> Result<String> {
    let parsed =
        reqwest::Url::parse(url).map_err(|error| ProviderError::BrowserError(error.to_string()))?;
    if parsed.scheme() != "https" || !is_opencode_host(parsed.host_str()) {
        return Err(ProviderError::BrowserError(
            "浏览器网址必须是 https://opencode.ai 或其子域名".to_string(),
        ));
    }

    let profile = AppConfig::config_dir()
        .map_err(|error| ProviderError::BrowserError(error.to_string()))?
        .join("chrome-opencode-profile");
    std::fs::create_dir_all(&profile)
        .map_err(|error| ProviderError::BrowserError(error.to_string()))?;

    let port = ensure_chrome(&profile, url).await?;
    let target = wait_for_target(port, url).await?;
    let websocket_url = target
        .web_socket_debugger_url
        .ok_or_else(|| ProviderError::BrowserError("Chrome 没有返回可调试页面".to_string()))?;
    evaluate_fetch(&websocket_url, url).await
}

fn is_opencode_host(host: Option<&str>) -> bool {
    host.is_some_and(|host| host == "opencode.ai" || host.ends_with(".opencode.ai"))
}

async fn ensure_chrome(profile: &Path, url: &str) -> Result<u16> {
    if let Some(port) = read_devtools_port(profile) {
        if devtools_ready(port).await {
            open_chrome(profile, url, false)?;
            return Ok(port);
        }
    }

    let chrome = find_chrome().ok_or_else(|| {
        ProviderError::BrowserError("未找到 Google Chrome，请先安装 Chrome".to_string())
    })?;
    Command::new(chrome)
        .arg("--remote-debugging-port=0")
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--new-window")
        .arg(url)
        .spawn()
        .map_err(|error| ProviderError::BrowserError(error.to_string()))?;

    let deadline = tokio::time::Instant::now() + START_TIMEOUT;
    loop {
        if let Some(port) = read_devtools_port(profile) {
            if devtools_ready(port).await {
                return Ok(port);
            }
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(ProviderError::BrowserError(
                "Chrome 启动超时，请确认窗口未被安全软件拦截".to_string(),
            ));
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

fn open_chrome(profile: &Path, url: &str, new_window: bool) -> Result<()> {
    let chrome = find_chrome().ok_or_else(|| {
        ProviderError::BrowserError("未找到 Google Chrome，请先安装 Chrome".to_string())
    })?;
    let mut command = Command::new(chrome);
    command.arg(format!("--user-data-dir={}", profile.display()));
    if new_window {
        command.arg("--new-window");
    }
    command
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|error| ProviderError::BrowserError(error.to_string()))
}

fn read_devtools_port(profile: &Path) -> Option<u16> {
    let text = std::fs::read_to_string(profile.join(DEVTOOLS_FILE)).ok()?;
    text.lines().next()?.trim().parse().ok()
}

async fn devtools_ready(port: u16) -> bool {
    reqwest::Client::new()
        .get(format!("http://127.0.0.1:{port}/json/version"))
        .timeout(Duration::from_secs(1))
        .send()
        .await
        .is_ok_and(|response| response.status().is_success())
}

async fn wait_for_target(port: u16, requested_url: &str) -> Result<DebugTarget> {
    let deadline = tokio::time::Instant::now() + LOGIN_TIMEOUT;
    loop {
        let targets = reqwest::Client::new()
            .get(format!("http://127.0.0.1:{port}/json/list"))
            .timeout(Duration::from_secs(2))
            .send()
            .await
            .map_err(ProviderError::from)?
            .error_for_status()
            .map_err(ProviderError::from)?
            .json::<Vec<DebugTarget>>()
            .await
            .map_err(ProviderError::from)?;
        if let Some(target) = targets.into_iter().find(|target| {
            target.web_socket_debugger_url.is_some()
                && target.url.trim_end_matches('/') == requested_url.trim_end_matches('/')
        }) {
            return Ok(target);
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(ProviderError::BrowserError(
                "未找到 OpenCode 浏览器页面".to_string(),
            ));
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

async fn evaluate_fetch(websocket_url: &str, url: &str) -> Result<String> {
    let deadline = tokio::time::Instant::now() + LOGIN_TIMEOUT;
    loop {
        match evaluate_page_once(websocket_url, url).await {
            Ok(body) => return Ok(body),
            Err(ProviderError::BrowserError(message))
                if tokio::time::Instant::now() < deadline
                    && (message.contains("unexpected page")
                        || message.contains("Execution context was destroyed")
                        || message.contains("Cannot find context")) =>
            {
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            Err(error) => return Err(error),
        }
    }
}

async fn evaluate_page_once(websocket_url: &str, url: &str) -> Result<String> {
    let (mut socket, _) = tokio_tungstenite::connect_async(websocket_url)
        .await
        .map_err(|error| ProviderError::BrowserError(error.to_string()))?;
    let encoded_url = serde_json::to_string(url)
        .map_err(|error| ProviderError::BrowserError(error.to_string()))?;
    let expression = format!(
        r#"(async()=>{{if(location.href.replace(/\/$/,'')!=={encoded_url}.replace(/\/$/,''))throw new Error('unexpected page '+location.href);if(document.readyState!=='complete')await new Promise(resolve=>addEventListener('load',resolve,{{once:true}}));const json=(document.contentType||'').includes('json');const text=json?(document.body?.innerText||''):(document.documentElement?.outerHTML||'');return JSON.stringify({{status:200,text}})}})()"#
    );
    socket
        .send(Message::Text(
            json!({
                "id": 1,
                "method": "Runtime.evaluate",
                "params": {
                    "expression": expression,
                    "awaitPromise": true,
                    "returnByValue": true
                }
            })
            .to_string()
            .into(),
        ))
        .await
        .map_err(|error| ProviderError::BrowserError(error.to_string()))?;

    while let Some(message) = socket.next().await {
        let message = message.map_err(|error| ProviderError::BrowserError(error.to_string()))?;
        let Message::Text(text) = message else {
            continue;
        };
        let value: Value = serde_json::from_str(&text)
            .map_err(|error| ProviderError::BrowserError(error.to_string()))?;
        if value.get("id").and_then(Value::as_u64) != Some(1) {
            continue;
        }
        if let Some(error) = value.get("error") {
            return Err(ProviderError::BrowserError(error.to_string()));
        }
        let raw = value
            .pointer("/result/result/value")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                let detail = value
                    .pointer("/result/exceptionDetails/exception/description")
                    .and_then(Value::as_str)
                    .or_else(|| {
                        value
                            .pointer("/result/result/description")
                            .and_then(Value::as_str)
                    })
                    .unwrap_or("页面尚未完成加载或尚未登录");
                ProviderError::BrowserError(format!(
                    "Chrome 页面请求失败：{detail}；请在打开的窗口中登录 OpenCode 后重试"
                ))
            })?;
        let result: Value = serde_json::from_str(raw)
            .map_err(|error| ProviderError::BrowserError(error.to_string()))?;
        let status = result.get("status").and_then(Value::as_u64).unwrap_or(0);
        let body = result
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !(200..300).contains(&status) {
            return Err(ProviderError::BrowserError(format!(
                "OpenCode 页面请求返回 HTTP {status}"
            )));
        }
        return Ok(body.to_string());
    }
    Err(ProviderError::BrowserError(
        "Chrome 调试连接已关闭".to_string(),
    ))
}

fn find_chrome() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let mut candidates = Vec::new();
        if let Ok(path) = std::env::var("LOCALAPPDATA") {
            candidates.push(PathBuf::from(path).join("Google/Chrome/Application/chrome.exe"));
        }
        for key in ["PROGRAMFILES", "PROGRAMFILES(X86)"] {
            if let Ok(path) = std::env::var(key) {
                candidates.push(PathBuf::from(path).join("Google/Chrome/Application/chrome.exe"));
            }
        }
        candidates.into_iter().find(|path| path.is_file())
    }
    #[cfg(target_os = "macos")]
    {
        let path = PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome");
        return path.is_file().then_some(path);
    }
    #[cfg(target_os = "linux")]
    {
        ["/usr/bin/google-chrome", "/usr/bin/google-chrome-stable"]
            .into_iter()
            .map(PathBuf::from)
            .find(|path| path.is_file())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_scope_only_accepts_opencode_https() {
        assert!(is_opencode_host(Some("opencode.ai")));
        assert!(is_opencode_host(Some("console.opencode.ai")));
        assert!(!is_opencode_host(Some("example.com")));
    }

    #[tokio::test]
    #[ignore = "launches a visible dedicated Chrome profile"]
    async fn dedicated_chrome_fetches_an_opencode_page() {
        let body = fetch_in_dedicated_chrome("https://opencode.ai/zen/go/v1/models")
            .await
            .unwrap();
        assert!(body.contains("\"data\""));
    }
}
