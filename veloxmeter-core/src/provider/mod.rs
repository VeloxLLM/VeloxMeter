//! Provider abstraction: usage providers and the `UsageProvider` trait.

pub mod chatgpt;
pub mod opencode;

use async_trait::async_trait;
use std::collections::HashMap;

use crate::error::Result;
use crate::usage::{ExecutionMode, FetchMethod, UsageQuota};

pub use opencode::{OpenCodeGoProvider, OpenCodeZenProvider};

/// Describes a single credential field a provider needs, surfaced to the UI
/// so the "Add Provider" screen can render the right inputs.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CredentialField {
    /// Environment variable / credential key (e.g. `OPENCODE_GO_API_KEY`).
    pub key: String,
    /// Human-readable label shown in the UI.
    pub label: String,
    /// Whether the value should be rendered as a password field.
    pub secret: bool,
    /// Whether the field must be filled to query this provider.
    pub required: bool,
    /// Fetch method for which this field is relevant.
    pub method: FetchMethod,
}

/// A provider that can report usage quotas.
#[async_trait]
pub trait UsageProvider: Send + Sync {
    /// Stable provider identifier (e.g. `opencode_go`).
    fn name(&self) -> &'static str;

    /// Human-readable description.
    fn description(&self) -> &'static str;

    /// Fetch methods this provider supports.
    fn supported_methods(&self) -> Vec<FetchMethod>;

    /// Credential fields the provider needs.
    fn credential_fields(&self) -> Vec<CredentialField> {
        Vec::new()
    }

    /// Whether the user has explicitly configured this provider.
    fn is_configured(&self, credentials: &HashMap<String, String>, method: FetchMethod) -> bool {
        let required: Vec<_> = self
            .credential_fields()
            .into_iter()
            .filter(|field| field.method == method && field.required)
            .collect();
        if method == FetchMethod::Browser && required.is_empty() {
            return true;
        }
        !required.is_empty()
            && required.iter().all(|field| {
                credentials
                    .get(&field.key)
                    .is_some_and(|value| !value.trim().is_empty())
            })
    }

    /// Execution modes this provider supports (default: Local only).
    fn supported_modes(&self) -> Vec<ExecutionMode> {
        vec![ExecutionMode::Local]
    }

    /// Fetch current usage quotas using the given method + execution mode.
    async fn fetch_usage(
        &self,
        method: &FetchMethod,
        mode: &ExecutionMode,
    ) -> Result<Vec<UsageQuota>>;
}

/// Return all built-in providers (currently OpenCode Go & Zen).
pub fn all_providers() -> Vec<Box<dyn UsageProvider>> {
    vec![
        Box::new(OpenCodeGoProvider::new()),
        Box::new(OpenCodeZenProvider::new()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opencode_defaults_to_api_credentials() {
        let provider = OpenCodeGoProvider::new();
        let mut credentials = HashMap::new();
        assert!(!provider.is_configured(&credentials, FetchMethod::Api));

        credentials.insert("OPENCODE_GO_API_KEY".to_string(), "key-example".to_string());
        assert!(!provider.is_configured(&credentials, FetchMethod::Api));
        credentials.insert(
            "OPENCODE_GO_API_URL".to_string(),
            "https://example.test/usage".to_string(),
        );
        assert!(provider.is_configured(&credentials, FetchMethod::Api));
        assert!(!provider.is_configured(&credentials, FetchMethod::CookieCurl));
    }
}
