//! Provider abstraction layer.
//!
//! A [`UsageProvider`] knows how to fetch usage data for one AI service,
//! optionally through several [`FetchMethod`] strategies.

pub mod opencode;
pub mod zed;

use async_trait::async_trait;

use crate::error::ProviderError;
use crate::usage::{FetchMethod, UsageInfo};

/// A provider for a single AI coding tool / LLM service.
#[async_trait]
pub trait UsageProvider: Send + Sync {
    /// Stable identifier, e.g. `"opencode_go"`.
    fn name(&self) -> &'static str;

    /// Human-readable description shown in the UI.
    fn description(&self) -> &'static str;

    /// Which fetch strategies this provider can use (in preference order).
    fn supported_methods(&self) -> Vec<FetchMethod>;

    /// Fetch the current usage metrics using the given method.
    async fn fetch_usage(&self, method: &FetchMethod) -> Result<Vec<UsageInfo>, ProviderError>;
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
