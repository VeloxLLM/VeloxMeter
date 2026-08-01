//! VeloxMeter core library.
//!
//! Provides the data models ([`usage`]), the [`provider::UsageProvider`]
//! abstraction, the three fetch strategies ([`fetch`]), the execution modes
//! ([`executor`]) and the built-in providers (OpenCode Go, OpenCode Zen).

pub mod cache;
pub mod config;
pub mod error;
pub mod executor;
pub mod fetch;
pub mod provider;
pub mod usage;

pub use error::{ProviderError, Result};
pub use provider::UsageProvider;
pub use usage::{
    ColorLevel, ExecutionMode, ExecutionModeKind, FetchMethod, TimeGranularity, UsageInfo,
    UsageQuota,
};
