//! Core data models: usage info, color level and fetch method.

use serde::{Deserialize, Serialize};

/// A single usage metric for a provider (e.g. "5-Hour Quota" or "Included Credit").
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageInfo {
    /// Human-readable name of this metric, e.g. "5-Hour Quota".
    pub name: String,
    /// Consumed amount, in the provider's own unit (usually USD).
    pub used: f64,
    /// Total allowance, in the same unit as [`used`](Self::used).
    pub total: f64,
    /// Optional extra detail line shown in the UI (reset time, sub-breakdown, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Computed percentage (0.0 - 100.0). Derived from `used`/`total` on construction.
    #[serde(default)]
    pub percentage: f64,
}

impl UsageInfo {
    /// Build a [`UsageInfo`] and compute its percentage automatically.
    pub fn new(name: impl Into<String>, used: f64, total: f64) -> Self {
        let percentage = if total > 0.0 {
            (used / total * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        Self {
            name: name.into(),
            used,
            total,
            detail: None,
            percentage,
        }
    }

    /// Builder-style helper to attach a detail line.
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Color level for the progress bar, based on the percentage.
    pub fn color_level(&self) -> ColorLevel {
        ColorLevel::from_percentage(self.percentage)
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FetchMethod {
    /// Direct REST API call using a key / token.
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
