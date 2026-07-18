//! App settings (capture policy for next SDK runs + listen ports).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::ports::{default_mcp_port, default_otlp_port};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CaptureMessages {
    Full,
    Preview,
    Off,
}

impl Default for CaptureMessages {
    fn default() -> Self {
        Self::Full
    }
}

impl CaptureMessages {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Preview => "preview",
            Self::Off => "off",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "full" => Some(Self::Full),
            "preview" => Some(Self::Preview),
            "off" => Some(Self::Off),
            _ => None,
        }
    }
}

fn default_mocks_enabled() -> bool {
    true
}

fn default_advanced_replay_enabled() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub capture_messages: CaptureMessages,
    /// Max chars per message content when truncating via Memory tab.
    pub truncate_chars_per_message: usize,
    /// OTLP/HTTP listen port (defaults from `packages/ports.json`).
    #[serde(default = "default_otlp_port")]
    pub otlp_port: u16,
    /// MCP listen port (defaults from `packages/ports.json`).
    #[serde(default = "default_mcp_port")]
    pub mcp_port: u16,
    /// Master switch for Tool Mocker. When false, `/mocks/resolve` always
    /// passthrough; per-rule `enabled` flags are preserved.
    #[serde(default = "default_mocks_enabled")]
    pub mocks_enabled: bool,
    /// Pro surface: allow Mode B (`with_llm`) Deterministic Replay.
    /// Default true until Phase 7 paywall; when false UI only offers tools_only.
    #[serde(default = "default_advanced_replay_enabled")]
    pub advanced_replay_enabled: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            capture_messages: CaptureMessages::Full,
            truncate_chars_per_message: 512,
            otlp_port: default_otlp_port(),
            mcp_port: default_mcp_port(),
            mocks_enabled: true,
            advanced_replay_enabled: true,
        }
    }
}

pub fn settings_path(data_dir: &Path) -> PathBuf {
    data_dir.join("settings.json")
}

pub fn load_settings(data_dir: &Path) -> AppSettings {
    let path = settings_path(data_dir);
    let Ok(raw) = fs::read_to_string(&path) else {
        return AppSettings::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_settings(data_dir: &Path, settings: &AppSettings) -> Result<(), String> {
    let path = settings_path(data_dir);
    let raw = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    fs::write(&path, raw).map_err(|e| e.to_string())
}
