//! Core data models: usage quotas, time granularity, fetch/execution modes.

use serde::{Deserialize, Serialize};

/// Time granularity of a usage quota.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimeGranularity {
    /// Rolling window of `hours` length (e.g. OpenCode's 5-hour quota).
    Rolling { hours: u32 },
    /// Weekly quota.
    Weekly,
    /// Monthly quota.
    Monthly,
    /// Provider-specific custom granularity (free-form label).
    Custom(String),
}

impl TimeGranularity {
    /// Short human-readable label, e.g. "5h", "Weekly", "Monthly".
    pub fn label(&self) -> String {
        match self {
            TimeGranularity::Rolling { hours } => format!("{hours}h"),
            TimeGranularity::Weekly => "Weekly".to_string(),
            TimeGranularity::Monthly => "Monthly".to_string(),
            TimeGranularity::Custom(s) => s.clone(),
        }
    }
}

/// The smallest unit of usage: a single named quota for a model / period.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageQuota {
    /// Quota name, e.g. "GPT-4 Turbo".
    pub name: String,
    /// Time granularity of this quota.
    pub granularity: TimeGranularity,
    /// Consumed amount.
    pub used: f64,
    /// Total allowance.
    pub total: f64,
    /// Unit of measurement, e.g. "USD", "credits", "requests".
    pub unit: String,
    /// Computed percentage (0.0 - 100.0). Derived from `used`/`total`.
    #[serde(default)]
    pub percentage: f64,
    /// Seconds until this quota window resets, when exposed by the provider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reset_in_secs: Option<u64>,
}

impl UsageQuota {
    /// Build a quota and compute its percentage automatically.
    pub fn new(
        name: impl Into<String>,
        granularity: TimeGranularity,
        used: f64,
        total: f64,
        unit: impl Into<String>,
    ) -> Self {
        let percentage = if total > 0.0 {
            (used / total * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        Self {
            name: name.into(),
            granularity,
            used,
            total,
            unit: unit.into(),
            percentage,
            reset_in_secs: None,
        }
    }

    /// Attach a provider-reported reset countdown.
    pub fn with_reset_in_secs(mut self, seconds: Option<u64>) -> Self {
        self.reset_in_secs = seconds;
        self
    }

    /// Color level for the progress bar based on the percentage.
    pub fn color_level(&self) -> ColorLevel {
        ColorLevel::from_percentage(self.percentage)
    }
}

/// A provider's full usage snapshot: a set of fine-grained quotas.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageInfo {
    /// Provider identifier, e.g. "opencode_go".
    pub provider_name: String,
    /// Fine-grained quota items.
    pub quotas: Vec<UsageQuota>,
}

impl UsageInfo {
    pub fn new(provider_name: impl Into<String>, quotas: Vec<UsageQuota>) -> Self {
        Self {
            provider_name: provider_name.into(),
            quotas,
        }
    }
}

/// Color level used to render progress bars in the dashboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorLevel {
    /// Healthy usage (< 70%).
    Green,
    /// Warning range (70% - 90%).
    Yellow,
    /// Critical usage (> 90%).
    Red,
}

impl ColorLevel {
    /// Map a percentage (0-100) to a [`ColorLevel`].
    pub fn from_percentage(p: f64) -> Self {
        if p > 90.0 {
            ColorLevel::Red
        } else if p >= 70.0 {
            ColorLevel::Yellow
        } else {
            ColorLevel::Green
        }
    }

    /// CSS / terminal color string for the level.
    pub fn as_color(&self) -> &'static str {
        match self {
            ColorLevel::Green => "#22c55e",
            ColorLevel::Yellow => "#eab308",
            ColorLevel::Red => "#ef4444",
        }
    }
}

/// Strategy used to retrieve usage data from a provider.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FetchMethod {
    /// Direct REST API call using a key / token.
    #[default]
    Api,
    /// HTTP request with cookies, scraping the usage page.
    CookieCurl,
    /// Browser automation against the usage page.
    Browser,
}

impl FetchMethod {
    /// All supported fetch methods.
    pub const ALL: [FetchMethod; 3] = [
        FetchMethod::Api,
        FetchMethod::CookieCurl,
        FetchMethod::Browser,
    ];

    /// Stable identifier used in URLs / API params.
    pub fn as_str(&self) -> &'static str {
        match self {
            FetchMethod::Api => "api",
            FetchMethod::CookieCurl => "cookie_curl",
            FetchMethod::Browser => "browser",
        }
    }
}

impl std::str::FromStr for FetchMethod {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "api" | "rest" => Ok(FetchMethod::Api),
            "cookie" | "cookie_curl" | "curl" => Ok(FetchMethod::CookieCurl),
            "browser" | "headless" => Ok(FetchMethod::Browser),
            other => Err(format!("unknown fetch method: {other}")),
        }
    }
}

/// Where the data-fetching HTTP request actually executes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExecutionMode {
    /// Run the request directly on this machine.
    Local,
    /// Forward the request through a proxy server.
    Proxy {
        /// Proxy URL, e.g. "http://127.0.0.1:7890" or "socks5://...".
        url: String,
        /// Optional auth type, e.g. "basic".
        #[serde(default, skip_serializing_if = "Option::is_none")]
        auth_type: Option<String>,
        /// Optional auth value (base64 user:pass for basic).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        auth_value: Option<String>,
    },
    /// Run the request on a remote host over SSH (executes curl remotely).
    Ssh {
        /// Remote host, e.g. "192.168.1.10".
        host: String,
        /// SSH port (default 22).
        #[serde(default = "default_ssh_port")]
        port: u16,
        /// SSH user.
        user: String,
        /// Auth type: "password" | "pubkey".
        #[serde(default = "default_ssh_auth")]
        auth_type: String,
        /// Password or path to private key.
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

impl ExecutionMode {
    /// All supported execution modes (for listings / UI).
    pub const ALL: [ExecutionModeKind; 3] = [
        ExecutionModeKind::Local,
        ExecutionModeKind::Proxy,
        ExecutionModeKind::Ssh,
    ];

    /// Kind identifier without payload, used in API listings.
    pub fn kind(&self) -> ExecutionModeKind {
        match self {
            ExecutionMode::Local => ExecutionModeKind::Local,
            ExecutionMode::Proxy { .. } => ExecutionModeKind::Proxy,
            ExecutionMode::Ssh { .. } => ExecutionModeKind::Ssh,
        }
    }
}

/// Lightweight identifier for an [`ExecutionMode`] (payload-free).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExecutionModeKind {
    Local,
    Proxy,
    Ssh,
}

impl ExecutionModeKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ExecutionModeKind::Local => "local",
            ExecutionModeKind::Proxy => "proxy",
            ExecutionModeKind::Ssh => "ssh",
        }
    }
}

impl std::str::FromStr for ExecutionModeKind {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "local" => Ok(ExecutionModeKind::Local),
            "proxy" => Ok(ExecutionModeKind::Proxy),
            "ssh" => Ok(ExecutionModeKind::Ssh),
            other => Err(format!("unknown execution mode: {other}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quota_percentage_is_computed_and_clamped() {
        assert_eq!(
            UsageQuota::new("quota", TimeGranularity::Monthly, 25.0, 100.0, "USD").percentage,
            25.0
        );
        assert_eq!(
            UsageQuota::new("quota", TimeGranularity::Monthly, 150.0, 100.0, "USD").percentage,
            100.0
        );
        assert_eq!(
            UsageQuota::new("quota", TimeGranularity::Monthly, 1.0, 0.0, "USD").percentage,
            0.0
        );
    }

    #[test]
    fn color_boundaries_match_the_dashboard_contract() {
        assert_eq!(ColorLevel::from_percentage(69.9), ColorLevel::Green);
        assert_eq!(ColorLevel::from_percentage(70.0), ColorLevel::Yellow);
        assert_eq!(ColorLevel::from_percentage(90.0), ColorLevel::Yellow);
        assert_eq!(ColorLevel::from_percentage(90.1), ColorLevel::Red);
    }
}
