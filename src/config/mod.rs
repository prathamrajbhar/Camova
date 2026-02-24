//! Application configuration — persisted as JSON in
//! `~/.config/camova/config.json`.

use anyhow::Context;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tracing::debug;

/// Serialisable application configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    /// Last-used camera device path.
    pub last_device: Option<String>,

    /// Last-used capture format index.
    pub last_format_index: usize,

    /// Directory where photos and videos are saved.
    pub output_dir: PathBuf,

    /// Whether mirror mode is enabled.
    pub mirror: bool,

    /// Whether dark mode is explicitly forced (always true in Camova).
    pub dark_mode: bool,

    /// Active filter name (`"none"`, `"grayscale"`, `"edge"`, `"blur"`, `"face"`).
    pub active_filter: String,

    /// Show grid overlay.
    pub show_grid: bool,

    /// Show histogram overlay.
    pub show_histogram: bool,

    /// Show timestamp watermark on captures.
    pub timestamp_watermark: bool,

    /// Screenshot timer delay in seconds (0 = instant).
    pub screenshot_delay_secs: u64,

    /// Port for the built-in REST API server.
    pub api_port: u16,

    /// Enable QR scanner mode.
    pub qr_scanner: bool,

    /// Enable motion detection.
    pub motion_detection: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            last_device: None,
            last_format_index: 0,
            output_dir: Self::default_output_dir(),
            mirror: false,
            dark_mode: true,
            active_filter: "none".into(),
            show_grid: false,
            show_histogram: false,
            timestamp_watermark: true,
            screenshot_delay_secs: 0,
            api_port: 8765,
            qr_scanner: false,
            motion_detection: false,
        }
    }
}

impl AppConfig {
    /// Load config from disk; falls back to [`Default`] if the file is absent.
    pub fn load() -> anyhow::Result<Self> {
        let path = Self::config_path();
        debug!("Loading config from {}", path.display());
        let data = std::fs::read_to_string(&path)
            .with_context(|| format!("Reading config file {}", path.display()))?;
        let cfg: AppConfig =
            serde_json::from_str(&data).context("Parsing config JSON")?;
        Ok(cfg)
    }

    /// Persist config to disk.
    pub fn save(&self) -> anyhow::Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).context("Creating config directory")?;
        }
        let data = serde_json::to_string_pretty(self).context("Serialising config")?;
        std::fs::write(&path, data)
            .with_context(|| format!("Writing config file {}", path.display()))?;
        debug!("Config saved to {}", path.display());
        Ok(())
    }

    // ── helpers ───────────────────────────────────────────────────────────

    fn config_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("camova")
            .join("config.json")
    }

    fn default_output_dir() -> PathBuf {
        dirs::video_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Camova")
    }
}
