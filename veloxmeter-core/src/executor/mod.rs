//! Execution modes: where an HTTP request actually runs.
//!
//! - [`execute_local`] runs the request directly on this machine.
//! - [`execute_proxy`] forwards the request through an HTTP/SOCKS proxy.
//! - [`execute_ssh`] connects to a remote host and runs `curl` there, returning
//!   the captured output to the local process.

use std::io::Read;

use crate::error::{ProviderError, Result};
use crate::usage::ExecutionMode;

/// What a provider hands to an executor in order to perform a request.
#[derive(Debug, Clone)]
pub struct FetchConfig {
    /// Target URL.
    pub url: String,
    /// Optional `Authorization` header value (e.g. `Bearer <token>`).
    pub auth_header: Option<String>,
    /// Optional `Cookie` header value.
    pub cookie: Option<String>,
    /// Optional extra headers (name, value).
    pub extra_headers: Vec<(String, String)>,
    /// POST body (rarely used for usage endpoints; kept for completeness).
    pub body: Option<String>,
    /// HTTP method. Defaults to GET.
    pub method: String,
}

impl FetchConfig {
    pub fn get(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            auth_header: None,
            cookie: None,
            extra_headers: vec![],
            body: None,
            method: "GET".to_string(),
        }
    }

    pub fn with_auth(mut self, auth: impl Into<String>) -> Self {
        self.auth_header = Some(auth.into());
        self
    }

    pub fn with_cookie(mut self, cookie: impl Into<String>) -> Self {
        self.cookie = Some(cookie.into());
        self
    }
}

/// Dispatch a [`FetchConfig`] through the chosen [`ExecutionMode`].
pub async fn execute(mode: &ExecutionMode, cfg: &FetchConfig) -> Result<String> {
    match mode {
        ExecutionMode::Local => execute_local(cfg).await,
        ExecutionMode::Proxy {
            url,
            auth_type,
            auth_value,
        } => execute_proxy(cfg, url, auth_type.clone(), auth_value.clone()).await,
        ExecutionMode::Ssh {
            host,
            port,
            user,
            auth_type,
            auth_value,
        } => {
            let cfg = cfg.clone();
            let host = host.clone();
            let user = user.clone();
            let auth_type = auth_type.clone();
            let auth_value = auth_value.clone();
            let port = *port;
            tokio::task::spawn_blocking(move || {
                execute_ssh(&cfg, &host, port, &user, &auth_type, auth_value)
            })
            .await
            .map_err(|e| ProviderError::SshError(format!("ssh worker failed: {e}")))?
        }
    }
}

/// Run the request locally using reqwest.
pub async fn execute_local(cfg: &FetchConfig) -> Result<String> {
    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(25))
        .build()?;
    execute_http(&client, cfg).await
}

async fn execute_http(client: &reqwest::Client, cfg: &FetchConfig) -> Result<String> {
    let method = cfg
        .method
        .parse::<reqwest::Method>()
        .map_err(|e| ProviderError::ApiError(format!("invalid method: {e}")))?;
    let mut req = client.request(method, &cfg.url);
    if !cfg
        .extra_headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("user-agent"))
    {
        req = req.header(reqwest::header::USER_AGENT, "VeloxMeter/0.1");
    }
    if let Some(a) = &cfg.auth_header {
        req = req.header(reqwest::header::AUTHORIZATION, a);
    }
    if let Some(c) = &cfg.cookie {
        req = req.header(reqwest::header::COOKIE, c);
    }
    for (k, v) in &cfg.extra_headers {
        req = req.header(k.as_str(), v.as_str());
    }
    if let Some(body) = &cfg.body {
        req = req.body(body.clone());
    }
    let resp = req.send().await?;
    let status = resp.status();
    let body = resp.text().await?;
    if !status.is_success() {
        return Err(ProviderError::ApiError(format!(
            "GET {} -> {status}: {body}",
            cfg.url
        )));
    }
    Ok(body)
}

/// Run the request through a proxy (HTTP or SOCKS).
pub async fn execute_proxy(
    cfg: &FetchConfig,
    proxy_url: &str,
    auth_type: Option<String>,
    auth_value: Option<String>,
) -> Result<String> {
    let mut proxy = reqwest::Proxy::all(proxy_url)
        .map_err(|e| ProviderError::ProxyError(format!("invalid proxy url `{proxy_url}`: {e}")))?;
    if auth_type.as_deref() == Some("basic") {
        if let Some(value) = auth_value {
            let (user, password) = value.split_once(':').unwrap_or((&value, ""));
            proxy = proxy.basic_auth(user, password);
        }
    }
    let client = reqwest::Client::builder()
        .proxy(proxy)
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(25))
        .build()
        .map_err(|e| ProviderError::ProxyError(e.to_string()))?;
    execute_http(&client, cfg).await
}

/// Run the request on a remote host via SSH, executing `curl` there.
pub fn execute_ssh(
    cfg: &FetchConfig,
    host: &str,
    port: u16,
    user: &str,
    auth_type: &str,
    auth_value: Option<String>,
) -> Result<String> {
    let tcp = std::net::TcpStream::connect((host, port))
        .map_err(|e| ProviderError::SshError(format!("connect {host}:{port}: {e}")))?;
    let mut sess = ssh2::Session::new().map_err(|e| ProviderError::SshError(e.to_string()))?;
    sess.set_tcp_stream(tcp);
    sess.handshake()
        .map_err(|e| ProviderError::SshError(format!("handshake: {e}")))?;

    match auth_type {
        "pubkey" => {
            let key = auth_value
                .ok_or_else(|| ProviderError::SshError("missing private key path".into()))?;
            sess.userauth_pubkey_file(user, None, std::path::Path::new(&key), None)
                .map_err(|e| ProviderError::SshError(format!("pubkey auth: {e}")))?;
        }
        _ => {
            let pass =
                auth_value.ok_or_else(|| ProviderError::SshError("missing password".into()))?;
            sess.userauth_password(user, &pass)
                .map_err(|e| ProviderError::SshError(format!("password auth: {e}")))?;
        }
    }

    if !sess.authenticated() {
        return Err(ProviderError::SshError("authentication failed".into()));
    }

    // Build a curl command that mirrors the local request.
    let mut cmd = format!("curl -sS --max-time 25 -X {}", shell_escape(&cfg.method));
    if let Some(a) = &cfg.auth_header {
        cmd.push_str(&format!(" -H 'Authorization: {}'", shell_escape(a)));
    }
    if let Some(c) = &cfg.cookie {
        cmd.push_str(&format!(" -H 'Cookie: {}'", shell_escape(c)));
    }
    for (k, v) in &cfg.extra_headers {
        cmd.push_str(&format!(" -H '{}: {}'", shell_escape(k), shell_escape(v)));
    }
    if let Some(body) = &cfg.body {
        cmd.push_str(&format!(" --data-raw '{}'", shell_escape(body)));
    }
    cmd.push_str(&format!(" '{}'", shell_escape(&cfg.url)));

    let mut channel = sess
        .channel_session()
        .map_err(|e| ProviderError::SshError(format!("open channel: {e}")))?;
    channel
        .exec(&cmd)
        .map_err(|e| ProviderError::SshError(format!("exec: {e}")))?;
    let mut output = String::new();
    channel
        .read_to_string(&mut output)
        .map_err(|e| ProviderError::SshError(format!("read: {e}")))?;
    channel.wait_close().ok();
    let exit = channel.exit_status().unwrap_or(-1);
    if exit != 0 {
        return Err(ProviderError::SshError(format!(
            "remote curl exited with {exit}: {output}"
        )));
    }
    Ok(output)
}

/// Minimal shell-single-quote escaping for building the remote curl command.
fn shell_escape(s: &str) -> String {
    s.replace('\'', "'\\''")
}
