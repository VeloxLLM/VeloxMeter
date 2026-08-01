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
use tokio::sync::RwLock;
use tower_http::cors::CorsLayer;
use tower_http::services::ServeDir;

use veloxmeter_core::provider::{all_providers, UsageProvider};
use veloxmeter_core::usage::{FetchMethod, UsageInfo};

/// Shared application state.
#[derive(Clone)]
pub struct AppState {
    /// Persisted credentials (in-memory + on-disk mirror).
    credentials: Arc<RwLock<HashMap<String, String>>>,
    /// Directory containing the built WebUI assets.
    #[allow(dead_code)]
    pub web_root: Option<String>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            credentials: Arc::new(RwLock::new(HashMap::new())),
            web_root: None,
        }
    }
}

impl AppState {
    /// Create state with a known WebUI root directory.
    pub fn new(web_root: Option<String>) -> Self {
        Self {
            credentials: Arc::new(RwLock::new(HashMap::new())),
            web_root,
        }
    }
}

/// One provider's usage result, as returned by the API.
#[derive(Serialize)]
pub struct ProviderUsage {
    pub name: String,
    pub description: String,
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub metrics: Vec<UsageInfo>,
}

/// Provider metadata for `/api/providers`.
#[derive(Serialize)]
pub struct ProviderMeta {
    pub name: String,
    pub description: String,
    pub supported_methods: Vec<String>,
}

/// Query params for `/api/usage/{provider}`.
#[derive(Deserialize)]
pub struct ProviderQuery {
    method: Option<String>,
}

/// Request body for `POST /api/credentials`.
#[derive(Deserialize)]
pub struct CredentialsInput {
    credentials: HashMap<String, String>,
}

/// Mask a credential value, keeping only the last 4 chars visible.
fn mask(value: &str) -> String {
    if value.len() <= 4 {
        "*".repeat(value.len())
    } else {
        format!("{}****{}", &value[..2], &value[value.len() - 2..])
    }
}

/// Find a provider by name (case-insensitive).
fn find_provider(name: &str) -> Option<Box<dyn UsageProvider>> {
    all_providers()
        .into_iter()
        .find(|p| p.name().eq_ignore_ascii_case(name))
}

/// Query one provider with the first available / requested method.
async fn query_provider(
    provider: Box<dyn UsageProvider>,
    requested: Option<FetchMethod>,
) -> ProviderUsage {
    let methods = provider.supported_methods();
    let chosen = requested
        .filter(|m| methods.contains(m))
        .or_else(|| methods.first().copied());

    match chosen {
        Some(method) => match provider.fetch_usage(&method).await {
            Ok(metrics) => ProviderUsage {
                name: provider.name().to_string(),
                description: provider.description().to_string(),
                method: method.as_str().to_string(),
                error: None,
                metrics,
            },
            Err(e) => ProviderUsage {
                name: provider.name().to_string(),
                description: provider.description().to_string(),
                method: method.as_str().to_string(),
                error: Some(e.to_string()),
                metrics: vec![],
            },
        },
        None => ProviderUsage {
            name: provider.name().to_string(),
            description: provider.description().to_string(),
            method: "none".to_string(),
            error: Some("no supported fetch method available".to_string()),
            metrics: vec![],
        },
    }
}

/// GET /api/usage — query every provider concurrently.
async fn api_usage_all(State(state): State<AppState>) -> Json<Vec<ProviderUsage>> {
    let providers = all_providers();
    let mut handles = vec![];
    for p in providers {
        let handle = tokio::spawn(query_provider(p, None));
        handles.push(handle);
    }
    let mut out = vec![];
    for h in handles {
        if let Ok(r) = h.await {
            out.push(r);
        }
    }
    let _ = state; // credentials applied via env at process start
    Json(out)
}

/// GET /api/usage/{provider}?method=api — query a single provider.
async fn api_usage_one(
    State(_state): State<AppState>,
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
        .and_then(|m| m.parse::<FetchMethod>().ok());
    let result = query_provider(provider, method).await;
    Json(result).into_response()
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
        })
        .collect();
    Json(out)
}

/// GET /api/credentials — return masked credentials.
async fn api_credentials_get(State(state): State<AppState>) -> Json<HashMap<String, String>> {
    let creds = state.credentials.read().await;
    let masked: HashMap<String, String> = creds
        .iter()
        .map(|(k, v)| (k.clone(), mask(v)))
        .collect();
    Json(masked)
}

/// POST /api/credentials — save credentials to the in-memory store + env.
async fn api_credentials_post(
    State(state): State<AppState>,
    Json(input): Json<CredentialsInput>,
) -> Response {
    let mut creds = state.credentials.write().await;
    for (k, v) in input.credentials.iter() {
        creds.insert(k.clone(), v.clone());
        // Make available to providers querying through env vars.
        std::env::set_var(k, v);
    }
    // Persist to a local file (sensitive — keep on user machine only).
    if let Err(e) = persist_credentials(&creds) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response();
    }
    Json(serde_json::json!({ "ok": true })).into_response()
}

/// Persist credentials to `<config_dir>/veloxmeter/credentials.json`.
fn persist_credentials(creds: &HashMap<String, String>) -> anyhow::Result<()> {
    let dir = config_dir()?;
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("credentials.json");
    let json = serde_json::to_string_pretty(creds)?;
    std::fs::write(path, json)?;
    Ok(())
}

/// Load persisted credentials (if any) into the in-memory store + env.
pub async fn load_persisted_credentials(state: &AppState) {
    if let Ok(dir) = config_dir() {
        let path = dir.join("credentials.json");
        if let Ok(text) = std::fs::read_to_string(path) {
            if let Ok(map) = serde_json::from_str::<HashMap<String, String>>(&text) {
                let mut creds = state.credentials.write().await;
                for (k, v) in map.iter() {
                    creds.insert(k.clone(), v.clone());
                    std::env::set_var(k, v);
                }
            }
        }
    }
}

/// Resolve the per-user config directory.
fn config_dir() -> anyhow::Result<std::path::PathBuf> {
    let base = dirs_config_root()
        .ok_or_else(|| anyhow::anyhow!("cannot resolve config directory"))?;
    Ok(base.join("veloxmeter"))
}

#[cfg(target_os = "windows")]
fn dirs_config_root() -> Option<std::path::PathBuf> {
    std::env::var("APPDATA").ok().map(std::path::PathBuf::from)
}
#[cfg(not(target_os = "windows"))]
fn dirs_config_root() -> Option<std::path::PathBuf> {
    std::env::var("XDG_CONFIG_HOME")
        .ok()
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var("HOME").ok().map(|h| std::path::PathBuf::from(h).join(".config")))
}

/// Build the axum router with all routes.
pub fn build_router(state: AppState) -> Router {
    let api = Router::new()
        .route("/api/usage", get(api_usage_all))
        .route("/api/usage/{provider}", get(api_usage_one))
        .route("/api/providers", get(api_providers))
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
