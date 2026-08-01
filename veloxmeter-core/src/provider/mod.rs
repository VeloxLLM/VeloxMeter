//! Provider abstraction layer.
//!
//! A [`UsageProvider`] knows how to fetch fine-grained usage data for one AI
//! service, through a [`FetchMethod`] and an [`ExecutionMode`].

pub mod opencode;
pub mod zed;

use async_trait::async_trait;

use crate::error::ProviderError;
use crate::usage::{ExecutionMode, FetchMethod, UsageQuota};

/// A provider for a single AI coding tool / LLM service.
#[async_trait]
pub trait UsageProvider: Send + Sync {
    /// Stable identifier, e.g. `"opencode_go"`.
    fn name(&self) -> &'static str;

    /// Human-readable description shown in the UI.
    fn description(&self) -> &'static str;

    /// Which fetch strategies this provider can use (in preference order).
    fn supported_methods(&self) -> Vec<FetchMethod>;

    /// Which execution modes this provider supports.
    fn supported_modes(&self) -> Vec<ExecutionMode> {
        vec![ExecutionMode::Local]
    }

    /// Fetch the current fine-grained quotas using the given method + mode.
    async fn fetch_usage(
        &self,
        method: &FetchMethod,
        mode: &ExecutionMode,
    ) -> Result<Vec<UsageQuota>, ProviderError>;
}

/// Convenience alias for a boxed provider.
pub type BoxedProvider = Box<dyn UsageProvider>;

/// Return every built-in provider, ready to be queried concurrently.
pub fn all_providers() -> Vec<BoxedProvider> {
    vec![
        Box::new(opencode::OpenCodeGoProvider::new()),
        Box::new(zed::ZedAiProvider::new()),
    ]
}
