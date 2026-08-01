//! axum HTTP server: REST API + static file serving for the WebUI.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use tower_http::cors::CorsLayer;
use tower_http::services::ServeDir;

use veloxmeter_core::cache::UsageCache;
use veloxmeter_core::config::AppConfig;
use veloxmeter_core::provider::{all_providers, UsageProvider};
use veloxmeter_core::usage::{ExecutionModeKind, FetchMethod, UsageQuota};

/// Shared application state.
#[derive(Clone)]
pub struct AppState {
    /// Cached provider usage + background refresher.
    pub cache: Arc<UsageCache>,
}

/// Query params for `/api/usage/{provider}`.
#[derive(Deserialize)]
pub struct ProviderQuery {
    method: Option<String>,
    mode: Option<String>,
}

/// Request body for `POST /api/refresh`.
#[derive(Deserialize)]
pub struct RefreshRequest {
    #[serde(default)]
    provider: Option<String>,
}

/// Provider metadata for `/api/providers`.
#[derive(Serialize)]
pub struct ProviderMeta {
    pub name: String,
    pub description: String,
    pub supported_methods: Vec<String>,
    pub supported_modes: Vec<String>,
}

/// Request body for `POST /api/credentials`.
#[derive(Deserialize)]
pub struct CredentialsInput {
    credentials: HashMap<String, String>,
}

/// Request body for `POST /api/config`.
#[derive(Deserialize)]
pub struct ConfigInput {
    #[serde(default)]
    execution_mode_kind: Option<String>,
    #[serde(default)]
    refresh_interval_secs: Option<u64>,
}

/// Find a provider by name (case-insensitive).
fn find_provider(name: &str) -> Option<Box<dyn UsageProvider>> {
    all_providers()
        .into_iter()
        .find(|p| p.name().eq_ignore_ascii_case(name))
}

/// GET /api/usage — return the cached snapshot of every provider.
async fn api_usage_all(State(state): State<AppState>) -> Json<Vec<veloxmeter_core::cache::ProviderUsage>> {
    Json(state.cache.snapshot().await)
}

/// GET /api/usage/{provider}?method=&mode= — live query of one provider.
/// Falls back to the cache for that provider if the live query fails.
async fn api_usage_one(
    State(state): State<AppState>,
    Path(name): Path<String>,
    Query(q): Query<ProviderQuery>,
) -> Response {
    let Some(provider) = find_provider(&name) else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "unknown provider", "provider": name })),
        )
            .into_response();
    };
    let method = q
        .method
        .and_then(|m| m.parse::<FetchMethod>().ok())
        .or_else(|| provider.supported_methods().first().copied())
        .unwrap_or(FetchMethod::Api);

    let mode_kind = q
        .mode
        .as_deref()
        .and_then(|m| m.parse::<ExecutionModeKind>().ok());

    let mode = match mode_kind {
        Some(ExecutionModeKind::Local) => veloxmeter_core::usage::ExecutionMode::Local,
        Some(_) => {
            // Proxy / Ssh requested: use the configured execution mode.
            let cfg = state.cache.config().await;
            cfg.execution_mode.clone()
        }
        None => {
            let cfg = state.cache.config().await;
            cfg.execution_mode.clone()
        }
    };

    match provider.fetch_usage(&method, &mode).await {
        Ok(quotas) => {
            let out = serde_json::json!({
                "name": provider.name(),
                "description": provider.description(),
                "method": method.as_str(),
                "mode": match &mode {
                    veloxmeter_core::usage::ExecutionMode::Local => "local",
                    veloxmeter_core::usage::ExecutionMode::Proxy { .. } => "proxy",
                    veloxmeter_core::usage::ExecutionMode::Ssh { .. } => "ssh",
                },
                "error": null,
                "quotas": quotas,
            });
            Json(out).into_response()
        }
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

/// GET /api/providers — list metadata for all providers.
async fn api_providers() -> Json<Vec<ProviderMeta>> {
    let out = all_providers()
        .into_iter()
        .map(|p| ProviderMeta {
            name: p.name().to_string(),
            description: p.description().to_string(),
            supported_methods: p
                .supported_methods()
                .iter()
                .map(|m| m.as_str().to_string())
                .collect(),
            supported_modes: p
                .supported_modes()
                .iter()
                .map(|m| match m {
                    veloxmeter_core::usage::ExecutionMode::Local => "local".to_string(),
                    veloxmeter_core::usage::ExecutionMode::Proxy { .. } => "proxy".to_string(),
                    veloxmeter_core::usage::ExecutionMode::Ssh { .. } => "ssh".to_string(),
                })
                .collect(),
        })
        .collect();
    Json(out)
}

/// POST /api/refresh — trigger an immediate cache refresh (optionally one provider).
async fn api_refresh(
    State(state): State<AppState>,
    Json(body): Json<RefreshRequest>,
) -> Response {
    state.cache.trigger_refresh();
    Json(serde_json::json!({ "ok": true, "provider": body.provider })).into_response()
}

/// GET /api/config — return the current configuration (credentials masked).
async fn api_config_get(State(state): State<AppState>) -> Json<AppConfig> {
    Json(state.cache.config().await)
}

/// POST /api/config — update execution mode / refresh interval.
async fn api_config_post(
    State(state): State<AppState>,
    Json(input): Json<ConfigInput>,
) -> Response {
    let mut cfg = state.cache.config().await;
    if let Some(kind) = input.execution_mode_kind {
        match kind.to_ascii_lowercase().as_str() {
            "local" => cfg.execution_mode = veloxmeter_core::usage::ExecutionMode::Local,
            "proxy" => {
                if !matches!(cfg.execution_mode, veloxmeter_core::usage::ExecutionMode::Proxy { .. })
                {
                    cfg.execution_mode =
                        veloxmeter_core::usage::ExecutionMode::Proxy {
                            url: String::new(),
                            auth_type: None,
                            auth_value: None,
                        };
                }
            }
            "ssh" => {
                if !matches!(cfg.execution_mode, veloxmeter_core::usage::ExecutionMode::Ssh { .. })
                {
                    cfg.execution_mode =
                        veloxmeter_core::usage::ExecutionMode::Ssh {
                            host: String::new(),
                            port: 22,
                            user: String::new(),
                            auth_type: "password".to_string(),
                            auth_value: None,
                        };
                }
            }
            other => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": format!("unknown mode: {other}") })),
                )
                    .into_response();
            }
        }
    }
    if let Some(secs) = input.refresh_interval_secs {
        cfg.refresh_interval_secs = secs;
    }
    state.cache.set_config(cfg).await;
    Json(serde_json::json!({ "ok": true })).into_response()
}

/// GET /api/credentials — return masked credentials.
async fn api_credentials_get(State(state): State<AppState>) -> Json<HashMap<String, String>> {
    let cfg = state.cache.config().await;
    let masked: HashMap<String, String> = cfg
        .credentials
        .iter()
        .map(|(k, v)| (k.clone(), mask(v)))
        .collect();
    Json(masked)
}

/// POST /api/credentials — save credentials to the in-memory store + env + disk.
async fn api_credentials_post(
    State(state): State<AppState>,
    Json(input): Json<CredentialsInput>,
) -> Response {
    let mut cfg = state.cache.config().await;
    for (k, v) in input.credentials.iter() {
        cfg.credentials.insert(k.clone(), v.clone());
        std::env::set_var(k, v);
    }
    if let Err(e) = cfg.save() {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response();
    }
    state.cache.set_config(cfg).await;
    Json(serde_json::json!({ "ok": true })).into_response()
}

/// Mask a credential value, keeping only the last 4 chars visible.
fn mask(value: &str) -> String {
    if value.len() <= 4 {
        "*".repeat(value.len())
    } else {
        format!("{}****{}", &value[..2], &value[value.len() - 2..])
    }
}

/// Build the axum router with all routes.
pub fn build_router(state: AppState) -> Router {
    let api = Router::new()
        .route("/api/usage", get(api_usage_all))
        .route("/api/usage/{provider}", get(api_usage_one))
        .route("/api/providers", get(api_providers))
        .route("/api/refresh", post(api_refresh))
        .route("/api/config", get(api_config_get))
        .route("/api/config", post(api_config_post))
        .route("/api/credentials", get(api_credentials_get))
        .route("/api/credentials", post(api_credentials_post));

    api.with_state(state).layer(CorsLayer::permissive())
}

/// Serve a built WebUI directory as fallback static files.
pub fn router_with_static(state: AppState, web_root: String) -> Router {
    build_router(state).fallback_service(ServeDir::new(web_root))
}

/// Bind to a free localhost port and return the bound address.
pub async fn bind_free_addr() -> anyhow::Result<SocketAddr> {
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    Ok(listener.local_addr()?)
}

/// Run the axum server on the given address (never returns in normal flow).
pub async fn run_server(router: Router, addr: SocketAddr) -> anyhow::Result<()> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, router).await?;
    Ok(())
}

/// Quota type re-export for convenience in callers.
#[allow(dead_code)]
pub type Quota = UsageQuota;
