//! Error types for VeloxMeter providers and fetch strategies.

use std::fmt;

/// Convience result alias used across the crate.
pub type Result<T> = std::result::Result<T, ProviderError>;

/// Errors that can occur while fetching usage data from a provider.
#[derive(Debug)]
pub enum ProviderError {
    /// Required credentials (API key / cookie / token) are missing.
    MissingCredentials(String),
    /// The remote API returned an error status or unexpected body.
    ApiError(String),
    /// Low-level network failure (DNS, TLS, connection reset, ...).
    NetworkError(String),
    /// Failed to parse the response (JSON / HTML scraping).
    ParseError(String),
    /// Browser automation failed or is unavailable.
    BrowserError(String),
    /// Proxy execution mode failed.
    ProxyError(String),
    /// SSH execution mode failed.
    SshError(String),
}

impl fmt::Display for ProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProviderError::MissingCredentials(s) => write!(f, "missing credentials: {s}"),
            ProviderError::ApiError(s) => write!(f, "api error: {s}"),
            ProviderError::NetworkError(s) => write!(f, "network error: {s}"),
            ProviderError::ParseError(s) => write!(f, "parse error: {s}"),
            ProviderError::BrowserError(s) => write!(f, "browser error: {s}"),
            ProviderError::ProxyError(s) => write!(f, "proxy error: {s}"),
            ProviderError::SshError(s) => write!(f, "ssh error: {s}"),
        }
    }
}

impl std::error::Error for ProviderError {}

impl From<reqwest::Error> for ProviderError {
    fn from(e: reqwest::Error) -> Self {
        if e.is_status() {
            ProviderError::ApiError(e.to_string())
        } else {
            ProviderError::NetworkError(e.to_string())
        }
    }
}

impl From<serde_json::Error> for ProviderError {
    fn from(e: serde_json::Error) -> Self {
        ProviderError::ParseError(e.to_string())
    }
}
