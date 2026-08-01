//! Local axum API and WebUI static-file server.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};

use veloxmeter_core::cache::{ProviderUsage, UsageCache};
use veloxmeter_core::config::{AccountAuthMethod, AccountProxy, ProviderAccount};
use veloxmeter_core::provider::{all_providers, CredentialField, UsageProvider};
use veloxmeter_core::usage::{ExecutionMode, ExecutionModeKind, FetchMethod};

#[derive(Clone)]
pub struct AppState {
    pub cache: Arc<UsageCache>,
}

#[derive(RustEmbed)]
#[folder = "dist/"]
struct WebAssets;

#[derive(Deserialize)]
pub struct ProviderQuery {
    method: Option<String>,
    mode: Option<String>,
}

#[derive(Default, Deserialize)]
pub struct RefreshRequest {
    #[serde(default)]
    provider: Option<String>,
}

#[derive(Serialize)]
pub struct ProviderMeta {
    pub name: String,
    pub description: String,
    pub supported_methods: Vec<String>,
    pub supported_modes: Vec<String>,
    pub credential_fields: Vec<CredentialField>,
    pub configured: bool,
    pub selected_method: String,
}

#[derive(Deserialize)]
pub struct CredentialsInput {
    #[serde(default)]
    credentials: HashMap<String, String>,
    provider: Option<String>,
    method: Option<FetchMethod>,
}

#[derive(Serialize)]
pub struct ProviderAccountView {
    id: String,
    provider: String,
    alias: String,
    warning_percent: Option<f64>,
    auth_method: AccountAuthMethod,
    credential_configured: bool,
    proxy_enabled: bool,
    proxy_url: Option<String>,
    proxy_username: Option<String>,
    proxy_password_configured: bool,
}

#[derive(Deserialize)]
pub struct ProviderAccountInput {
    #[serde(default)]
    id: Option<String>,
    provider: String,
    alias: String,
    #[serde(default)]
    cookie: Option<String>,
    #[serde(default)]
    access_token: Option<String>,
    #[serde(default)]
    auth_method: Option<AccountAuthMethod>,
    #[serde(default)]
    use_socks5_proxy: Option<bool>,
    #[serde(default)]
    proxy_url: Option<String>,
    #[serde(default)]
    proxy_username: Option<String>,
    #[serde(default)]
    proxy_password: Option<String>,
    #[serde(default)]
    warning_percent: Option<f64>,
    #[serde(default)]
    use_global_warning: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExecutionModeDto {
    Local,
    Proxy {
        url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        auth_type: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        auth_value: Option<String>,
    },
    Ssh {
        host: String,
        #[serde(default = "default_ssh_port")]
        port: u16,
        user: String,
        #[serde(default = "default_ssh_auth")]
        auth_type: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        auth_value: Option<String>,
    },
}

fn default_ssh_port() -> u16 {
    22
}

fn default_ssh_auth() -> String {
    "password".to_string()
}

impl From<ExecutionModeDto> for ExecutionMode {
    fn from(value: ExecutionModeDto) -> Self {
        match value {
            ExecutionModeDto::Local => ExecutionMode::Local,
            ExecutionModeDto::Proxy {
                url,
                auth_type,
                auth_value,
            } => ExecutionMode::Proxy {
                url,
                auth_type,
                auth_value,
            },
            ExecutionModeDto::Ssh {
                host,
                port,
                user,
                auth_type,
                auth_value,
            } => ExecutionMode::Ssh {
                host,
                port,
                user,
                auth_type,
                auth_value,
            },
        }
    }
}

impl From<&ExecutionMode> for ExecutionModeDto {
    fn from(value: &ExecutionMode) -> Self {
        match value {
            ExecutionMode::Local => Self::Local,
            ExecutionMode::Proxy { url, auth_type, .. } => Self::Proxy {
                url: url.clone(),
                auth_type: auth_type.clone(),
                auth_value: None,
            },
            ExecutionMode::Ssh {
                host,
                port,
                user,
                auth_type,
                ..
            } => Self::Ssh {
                host: host.clone(),
                port: *port,
                user: user.clone(),
                auth_type: auth_type.clone(),
                auth_value: None,
            },
        }
    }
}

#[derive(Serialize)]
pub struct ConfigView {
    execution_mode: ExecutionModeDto,
    refresh_interval_secs: u64,
    global_warning_percent: f64,
    version: &'static str,
}

#[derive(Deserialize)]
pub struct ConfigInput {
    #[serde(default)]
    execution_mode: Option<ExecutionModeDto>,
    #[serde(default)]
    refresh_interval_secs: Option<u64>,
    #[serde(default)]
    global_warning_percent: Option<f64>,
}

fn find_provider(name: &str) -> Option<Box<dyn UsageProvider>> {
    all_providers()
        .into_iter()
        .find(|provider| provider.name().eq_ignore_ascii_case(name))
}

async fn api_usage_all(State(state): State<AppState>) -> Json<Vec<ProviderUsage>> {
    Json(state.cache.snapshot().await)
}

async fn api_usage_one(
    State(state): State<AppState>,
    Path(name): Path<String>,
    Query(query): Query<ProviderQuery>,
) -> Response {
    let Some(provider) = find_provider(&name) else {
        return api_error(StatusCode::NOT_FOUND, "unknown_provider", "未知 Provider");
    };
    let config = state.cache.config().await;
    let configured_method = config.provider_method(provider.name());
    if !provider.is_configured(&config.credentials, configured_method) {
        return api_error(
            StatusCode::CONFLICT,
            "provider_not_configured",
            "请先手动添加该 Provider",
        );
    }

    let method = match query.method {
        Some(value) => match value.parse::<FetchMethod>() {
            Ok(method) if provider.supported_methods().contains(&method) => method,
            _ => {
                return api_error(
                    StatusCode::BAD_REQUEST,
                    "unsupported_method",
                    "该 Provider 不支持指定获取方式",
                )
            }
        },
        None => configured_method,
    };

    let mode = match query
        .mode
        .as_deref()
        .and_then(|value| value.parse::<ExecutionModeKind>().ok())
    {
        Some(ExecutionModeKind::Local) => ExecutionMode::Local,
        Some(requested) if config.execution_mode.kind() == requested => config.execution_mode,
        Some(_) => {
            return api_error(
                StatusCode::BAD_REQUEST,
                "mode_not_configured",
                "请先在设置中配置该执行模式",
            )
        }
        None => config.execution_mode,
    };

    match provider.fetch_usage(&method, &mode).await {
        Ok(quotas) => Json(serde_json::json!({
            "name": provider.name(),
            "description": provider.description(),
            "method": method.as_str(),
            "mode": mode.kind().as_str(),
            "error": null,
            "quotas": quotas,
        }))
        .into_response(),
        Err(error) => api_error(
            StatusCode::BAD_GATEWAY,
            "provider_error",
            &error.to_string(),
        ),
    }
}

async fn api_providers(State(state): State<AppState>) -> Json<Vec<ProviderMeta>> {
    let config = state.cache.config().await;
    let providers = all_providers()
        .into_iter()
        .map(|provider| {
            let selected_method = config.provider_method(provider.name());
            ProviderMeta {
                name: provider.name().to_string(),
                description: provider.description().to_string(),
                supported_methods: provider
                    .supported_methods()
                    .iter()
                    .map(|method| method.as_str().to_string())
                    .collect(),
                supported_modes: provider
                    .supported_modes()
                    .iter()
                    .map(|mode| mode.kind().as_str().to_string())
                    .collect(),
                credential_fields: provider.credential_fields(),
                configured: provider.is_configured(&config.credentials, selected_method),
                selected_method: selected_method.as_str().to_string(),
            }
        })
        .collect();
    Json(providers)
}

async fn api_refresh(State(state): State<AppState>, Json(body): Json<RefreshRequest>) -> Response {
    if let Some(provider) = body.provider.as_deref() {
        if find_provider(provider).is_none() {
            return api_error(StatusCode::NOT_FOUND, "unknown_provider", "未知 Provider");
        }
    }
    state.cache.refresh_all().await;
    Json(serde_json::json!({
        "ok": true,
        "provider": body.provider,
        "usage": state.cache.snapshot().await,
    }))
    .into_response()
}

async fn api_config_get(State(state): State<AppState>) -> Json<ConfigView> {
    let config = state.cache.config().await;
    Json(ConfigView {
        execution_mode: ExecutionModeDto::from(&config.execution_mode),
        refresh_interval_secs: config.refresh_interval_secs,
        global_warning_percent: config.global_warning_percent,
        version: env!("CARGO_PKG_VERSION"),
    })
}

async fn api_config_post(
    State(state): State<AppState>,
    Json(input): Json<ConfigInput>,
) -> Response {
    let mut config = state.cache.config().await;
    if let Some(mode) = input.execution_mode {
        config.execution_mode = mode.into();
    }
    if let Some(seconds) = input.refresh_interval_secs {
        config.refresh_interval_secs = seconds;
    }
    if let Some(percent) = input.global_warning_percent {
        config.global_warning_percent = percent;
    }
    match state.cache.set_config(config).await {
        Ok(()) => Json(serde_json::json!({ "ok": true })).into_response(),
        Err(error) => api_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_config",
            &error.to_string(),
        ),
    }
}

async fn api_accounts_get(State(state): State<AppState>) -> Json<Vec<ProviderAccountView>> {
    let config = state.cache.config().await;
    Json(
        config
            .provider_accounts
            .into_iter()
            .map(|account| ProviderAccountView {
                credential_configured: match account.auth_method {
                    AccountAuthMethod::Cookie => !account.cookie.trim().is_empty(),
                    AccountAuthMethod::AccessToken => !account.access_token.trim().is_empty(),
                    AccountAuthMethod::CodexLocal => true,
                },
                proxy_enabled: account.proxy.is_some(),
                proxy_url: account.proxy.as_ref().map(|proxy| proxy.url.clone()),
                proxy_username: account
                    .proxy
                    .as_ref()
                    .and_then(|proxy| (!proxy.username.is_empty()).then(|| proxy.username.clone())),
                proxy_password_configured: account
                    .proxy
                    .as_ref()
                    .is_some_and(|proxy| !proxy.password.is_empty()),
                id: account.id,
                provider: account.provider,
                alias: account.alias,
                warning_percent: account.warning_percent,
                auth_method: account.auth_method,
            })
            .collect(),
    )
}

async fn api_accounts_post(
    State(state): State<AppState>,
    Json(input): Json<ProviderAccountInput>,
) -> Response {
    let alias = input.alias.trim();
    if !matches!(input.provider.as_str(), "opencode" | "chatgpt") {
        return api_error(
            StatusCode::BAD_REQUEST,
            "unknown_provider",
            "目前只支持 OpenCode 和 ChatGPT",
        );
    }
    if alias.is_empty() || alias.chars().count() > 40 {
        return api_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_alias",
            "账号别名需要填写，且不能超过 40 个字符",
        );
    }
    let normalized_cookie = match input.cookie.as_deref().map(str::trim) {
        Some(value) if value.contains('\r') || value.contains('\n') || value.contains("\\_") => {
            return api_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_cookie_format",
                "Cookie 不能包含换行或转义反斜杠，请直接复制浏览器中的原始值",
            )
        }
        Some(value)
            if value
                .get(..7)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("cookie:")) =>
        {
            Some(value[7..].trim().to_string())
        }
        Some(value) if !value.is_empty() => Some(value.to_string()),
        _ => None,
    };
    let normalized_access_token = input
        .access_token
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            value
                .strip_prefix("Bearer ")
                .or_else(|| value.strip_prefix("bearer "))
                .unwrap_or(value)
                .trim()
                .to_string()
        });
    if input
        .warning_percent
        .is_some_and(|value| !(0.0..=100.0).contains(&value))
    {
        return api_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_warning_percent",
            "预警百分比必须在 0 到 100 之间",
        );
    }

    let mut config = state.cache.config().await;
    if config.provider_accounts.iter().any(|account| {
        account.alias.eq_ignore_ascii_case(alias) && input.id.as_deref() != Some(&account.id)
    }) {
        return api_error(
            StatusCode::CONFLICT,
            "duplicate_alias",
            "账号别名已存在，请换一个名称",
        );
    }

    if let Some(id) = input.id.as_deref() {
        let Some(account) = config
            .provider_accounts
            .iter_mut()
            .find(|account| account.id == id)
        else {
            return api_error(StatusCode::NOT_FOUND, "unknown_account", "账号不存在");
        };
        if account.provider != input.provider {
            return api_error(
                StatusCode::BAD_REQUEST,
                "provider_cannot_change",
                "编辑账号时不能更换供应商",
            );
        }
        account.alias = alias.to_string();
        let next_auth = if account.provider == "opencode" {
            AccountAuthMethod::Cookie
        } else {
            input.auth_method.unwrap_or(account.auth_method)
        };
        if next_auth != account.auth_method {
            account.cookie.clear();
            account.access_token.clear();
        }
        account.auth_method = next_auth;
        match account.auth_method {
            AccountAuthMethod::Cookie => {
                if let Some(cookie) = normalized_cookie.as_deref() {
                    account.cookie = cookie.to_string();
                }
                if account.cookie.trim().is_empty() {
                    return api_error(
                        StatusCode::UNPROCESSABLE_ENTITY,
                        "missing_cookie",
                        "请选择 Cookie 后粘贴完整 Cookie",
                    );
                }
                account.access_token.clear();
            }
            AccountAuthMethod::AccessToken => {
                if let Some(token) = normalized_access_token.as_deref() {
                    account.access_token = token.to_string();
                }
                if account.access_token.trim().is_empty() {
                    return api_error(
                        StatusCode::UNPROCESSABLE_ENTITY,
                        "missing_access_token",
                        "请选择 Access Token 后粘贴 Token",
                    );
                }
                account.cookie.clear();
            }
            AccountAuthMethod::CodexLocal => {
                account.cookie.clear();
                account.access_token.clear();
            }
        }
        if let Err(response) = update_account_proxy(account, &input) {
            return *response;
        }
        if input.use_global_warning == Some(true) {
            account.warning_percent = None;
        } else if let Some(percent) = input.warning_percent {
            account.warning_percent = Some(percent);
        }
    } else {
        let auth_method = if input.provider == "opencode" {
            AccountAuthMethod::Cookie
        } else {
            input.auth_method.unwrap_or(AccountAuthMethod::CodexLocal)
        };
        let cookie = normalized_cookie.unwrap_or_default();
        let access_token = normalized_access_token.unwrap_or_default();
        if auth_method == AccountAuthMethod::Cookie && cookie.is_empty() {
            return api_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                "missing_cookie",
                "请粘贴完整 Cookie",
            );
        }
        if auth_method == AccountAuthMethod::AccessToken && access_token.is_empty() {
            return api_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                "missing_access_token",
                "请粘贴 ChatGPT Access Token",
            );
        }
        let id = format!(
            "{}-{:x}",
            input.provider,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or_default()
        );
        let mut account = ProviderAccount {
            id,
            provider: input.provider.clone(),
            alias: alias.to_string(),
            cookie,
            access_token,
            auth_method,
            proxy: None,
            warning_percent: if input.use_global_warning == Some(true) {
                None
            } else {
                input.warning_percent
            },
        };
        if let Err(response) = update_account_proxy(&mut account, &input) {
            return *response;
        }
        config.provider_accounts.push(account);
    }
    config.execution_mode = ExecutionMode::Local;
    config.refresh_interval_secs = 90;
    config.credentials.remove("OPENCODE_COOKIE");
    config.provider_methods.remove("opencode_go");
    config.provider_methods.remove("opencode_zen");

    match state.cache.set_config(config).await {
        Ok(()) => Json(serde_json::json!({ "ok": true })).into_response(),
        Err(error) => api_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_account",
            &error.to_string(),
        ),
    }
}

fn update_account_proxy(
    account: &mut ProviderAccount,
    input: &ProviderAccountInput,
) -> std::result::Result<(), Box<Response>> {
    let Some(enabled) = input.use_socks5_proxy else {
        return Ok(());
    };
    if !enabled {
        account.proxy = None;
        return Ok(());
    }
    if account.provider != "chatgpt" {
        return Err(Box::new(api_error(
            StatusCode::BAD_REQUEST,
            "proxy_not_supported",
            "SOCKS5 代理目前只用于 ChatGPT 账号",
        )));
    }
    let previous = account.proxy.as_ref();
    let url = input
        .proxy_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| previous.map(|proxy| proxy.url.clone()))
        .ok_or_else(|| {
            Box::new(api_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                "missing_proxy_url",
                "启用 SOCKS5 后必须填写代理地址",
            ))
        })?;
    let username = input
        .proxy_username
        .as_deref()
        .map(str::trim)
        .map(str::to_string)
        .unwrap_or_else(|| {
            previous
                .map(|proxy| proxy.username.clone())
                .unwrap_or_default()
        });
    let password = input
        .proxy_password
        .as_deref()
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            previous
                .map(|proxy| proxy.password.clone())
                .unwrap_or_default()
        });
    account.proxy = Some(AccountProxy {
        url,
        username,
        password,
    });
    Ok(())
}

async fn api_account_delete(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    let mut config = state.cache.config().await;
    let before = config.provider_accounts.len();
    config.provider_accounts.retain(|account| account.id != id);
    if config.provider_accounts.len() == before {
        return api_error(StatusCode::NOT_FOUND, "unknown_account", "账号不存在");
    }
    match state.cache.set_config(config).await {
        Ok(()) => Json(serde_json::json!({ "ok": true })).into_response(),
        Err(error) => api_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_account",
            &error.to_string(),
        ),
    }
}

/// Only configuration state is returned. Credential values never cross a GET API.
async fn api_credentials_get(State(state): State<AppState>) -> Json<HashMap<String, bool>> {
    let config = state.cache.config().await;
    Json(
        config
            .credentials
            .iter()
            .map(|(key, value)| (key.clone(), !value.trim().is_empty()))
            .collect(),
    )
}

async fn api_credentials_post(
    State(state): State<AppState>,
    Json(input): Json<CredentialsInput>,
) -> Response {
    let allowed: HashSet<String> = all_providers()
        .into_iter()
        .flat_map(|provider| provider.credential_fields())
        .map(|field| field.key)
        .collect();
    if let Some(key) = input.credentials.keys().find(|key| !allowed.contains(*key)) {
        return api_error(
            StatusCode::BAD_REQUEST,
            "unknown_credential",
            &format!("不允许的凭证字段：{key}"),
        );
    }

    let mut config = state.cache.config().await;
    if input.provider.is_some() != input.method.is_some() {
        return api_error(
            StatusCode::BAD_REQUEST,
            "incomplete_provider_method",
            "provider 和 method 必须同时提交",
        );
    }
    let method_selection = input.provider.clone().zip(input.method);
    if let Some((provider_name, method)) = &method_selection {
        let Some(provider) = find_provider(provider_name) else {
            return api_error(StatusCode::NOT_FOUND, "unknown_provider", "未知 Provider");
        };
        if !provider.supported_methods().contains(method) {
            return api_error(
                StatusCode::BAD_REQUEST,
                "unsupported_method",
                "该 Provider 不支持指定获取方式",
            );
        }
        config
            .provider_methods
            .insert(provider_name.clone(), *method);
    }
    for (key, value) in input.credentials {
        let value = value.trim().to_string();
        if value.contains("****") {
            return api_error(
                StatusCode::BAD_REQUEST,
                "masked_credential",
                "不能把掩码值保存为凭证",
            );
        }
        if value.is_empty() {
            config.credentials.remove(&key);
        } else {
            config.credentials.insert(key, value);
        }
    }

    if let Some((provider_name, method)) = &method_selection {
        let provider = find_provider(provider_name).expect("provider was validated above");
        if !provider.is_configured(&config.credentials, *method) {
            return api_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                "missing_method_fields",
                "请填写当前获取方式的全部必填项",
            );
        }
    }

    match state.cache.set_config(config).await {
        Ok(()) => Json(serde_json::json!({ "ok": true })).into_response(),
        Err(error) => api_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_credentials",
            &error.to_string(),
        ),
    }
}

fn api_error(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(serde_json::json!({ "error": { "code": code, "message": message } })),
    )
        .into_response()
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/api/usage", get(api_usage_all))
        .route("/api/usage/:provider", get(api_usage_one))
        .route("/api/providers", get(api_providers))
        .route("/api/refresh", post(api_refresh))
        .route("/api/config", get(api_config_get).post(api_config_post))
        .route(
            "/api/accounts",
            get(api_accounts_get).post(api_accounts_post),
        )
        .route("/api/accounts/:id", delete(api_account_delete))
        .route(
            "/api/credentials",
            get(api_credentials_get).post(api_credentials_post),
        )
        .with_state(state)
        .fallback(serve_web_asset)
}

async fn serve_web_asset(uri: Uri) -> Response {
    let requested = uri.path().trim_start_matches('/');
    if requested.starts_with("api/") {
        return api_error(StatusCode::NOT_FOUND, "not_found", "API 路径不存在");
    }
    let path = if requested.is_empty() {
        "index.html"
    } else {
        requested
    };
    match WebAssets::get(path).or_else(|| WebAssets::get("index.html")) {
        Some(asset) => {
            let mime = mime_guess::from_path(path).first_or_octet_stream();
            (
                [
                    (header::CONTENT_TYPE, mime.as_ref()),
                    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                    (header::REFERRER_POLICY, "no-referrer"),
                    (
                        header::CONTENT_SECURITY_POLICY,
                        "default-src 'self'; connect-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; script-src 'self'",
                    ),
                ],
                Body::from(asset.data.into_owned()),
            )
                .into_response()
        }
        None => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "webui_missing",
            "WebUI 构建资源缺失",
        ),
    }
}

/// Bind once to a random localhost port. The same listener is passed to axum,
/// removing the old close-and-rebind race.
pub async fn bind_listener() -> anyhow::Result<tokio::net::TcpListener> {
    Ok(tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?)
}

pub async fn run_server(router: Router, listener: tokio::net::TcpListener) -> anyhow::Result<()> {
    axum::serve(listener, router).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{to_bytes, Body};
    use axum::http::Request;
    use tower::ServiceExt;
    use veloxmeter_core::config::AppConfig;

    fn test_app() -> Router {
        let cache = UsageCache::new_ephemeral(AppConfig::default());
        build_router(AppState { cache })
    }

    #[tokio::test]
    async fn provider_catalog_only_contains_opencode_and_starts_unconfigured() {
        let response = test_app()
            .oneshot(
                Request::builder()
                    .uri("/api/providers")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let providers: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let providers = providers.as_array().unwrap();
        assert_eq!(providers.len(), 2);
        assert!(providers.iter().all(
            |provider| provider["name"] == "opencode_go" || provider["name"] == "opencode_zen"
        ));
        assert!(providers
            .iter()
            .all(|provider| provider["configured"] == false));
        assert!(providers
            .iter()
            .all(|provider| provider["selected_method"] == "api"));
        assert!(providers.iter().all(|provider| {
            provider["supported_methods"] == serde_json::json!(["api", "cookie_curl", "browser"])
        }));
    }

    #[tokio::test]
    async fn config_get_never_contains_credentials() {
        let response = test_app()
            .oneshot(
                Request::builder()
                    .uri("/api/config")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        assert!(!text.contains("credentials"));
        assert!(!text.contains("COOKIE"));
    }

    #[tokio::test]
    async fn embedded_webui_is_served_at_root() {
        let response = test_app()
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "text/html");
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        assert!(text.contains("<div id=\"root\"></div>"));
    }

    #[tokio::test]
    async fn chatgpt_account_view_never_exposes_credentials_or_proxy_password() {
        let app = test_app();
        let payload = serde_json::json!({
            "provider": "chatgpt",
            "alias": "ChatGPT Test",
            "auth_method": "access_token",
            "access_token": "secret-access-token",
            "use_global_warning": true,
            "use_socks5_proxy": true,
            "proxy_url": "socks5h://127.0.0.1:1080",
            "proxy_username": "proxy-user",
            "proxy_password": "secret-proxy-password"
        });
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/accounts")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/accounts")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        assert!(!text.contains("secret-access-token"));
        assert!(!text.contains("secret-proxy-password"));
        assert!(text.contains("\"auth_method\":\"access_token\""));
        assert!(text.contains("\"proxy_enabled\":true"));
        assert!(text.contains("\"proxy_password_configured\":true"));

        let accounts: serde_json::Value = serde_json::from_str(&text).unwrap();
        let id = accounts[0]["id"].as_str().unwrap();
        let edit = serde_json::json!({
            "id": id,
            "provider": "chatgpt",
            "alias": "ChatGPT Edited",
            "auth_method": "access_token",
            "use_global_warning": true,
            "use_socks5_proxy": true,
            "proxy_url": "socks5h://127.0.0.1:1080",
            "proxy_username": "proxy-user"
        });
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/accounts")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(edit.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
}
