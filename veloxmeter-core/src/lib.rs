//! VeloxMeter core library.
//!
//! Provides the data models, the [`provider::UsageProvider`] abstraction,
//! the three fetch strategies ([`fetch`]) and the built-in providers
//! (OpenCode Go, Zed AI).

pub mod error;
pub mod fetch;
pub mod provider;
pub mod usage;

pub use error::{ProviderError, Result};
pub use provider::UsageProvider;
pub use usage::{ColorLevel, FetchMethod, UsageInfo};
