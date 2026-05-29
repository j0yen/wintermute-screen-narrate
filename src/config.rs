//! TOML configuration loading with defaults.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Top-level configuration for wm-screen-narrate.
#[derive(Debug, Deserialize, Serialize, Clone)]
pub(crate) struct Config {
    /// Maximum API calls per day (default: 100).
    #[serde(default = "default_daily_limit")]
    pub(crate) daily_limit: u32,
    /// Whether full-screen capture is enabled without explicit `--region screen` (default: false).
    #[serde(default)]
    pub(crate) allow_fullscreen_default: bool,
    /// Default model to use (default: `claude-sonnet-4-5`).
    #[serde(default = "default_model")]
    pub(crate) default_model: String,
    /// Screenshot TTL in seconds (default: 60).
    #[serde(default = "default_screenshot_ttl_secs")]
    pub(crate) screenshot_ttl_secs: u64,
}

const fn default_daily_limit() -> u32 {
    100
}

fn default_model() -> String {
    "claude-sonnet-4-5".to_owned()
}

const fn default_screenshot_ttl_secs() -> u64 {
    60
}

impl Default for Config {
    fn default() -> Self {
        Self {
            daily_limit: default_daily_limit(),
            allow_fullscreen_default: false,
            default_model: default_model(),
            screenshot_ttl_secs: default_screenshot_ttl_secs(),
        }
    }
}

/// Returns the path to the config file.
///
/// # Errors
/// Returns error if the config directory cannot be determined.
pub(crate) fn config_path() -> Result<PathBuf> {
    let config_dir = dirs::config_dir()
        .ok_or_else(|| anyhow::anyhow!("cannot determine config directory"))?;
    Ok(config_dir.join("wintermute").join("screen-narrate.toml"))
}

/// Loads config from disk, falling back to defaults if absent.
///
/// # Errors
/// Returns error if the config file exists but cannot be parsed.
pub(crate) fn load_config() -> Result<Config> {
    let path = config_path()?;
    if !path.exists() {
        return Ok(Config::default());
    }
    let contents = std::fs::read_to_string(&path)?;
    let config: Config = toml::from_str(&contents)
        .map_err(|e| anyhow::anyhow!("config parse error in {}: {}", path.display(), e))?;
    Ok(config)
}
