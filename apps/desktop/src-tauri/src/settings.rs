//! App settings (storage, mocks, replay, and listen ports).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::app_icon::AppIconPreference;
use crate::ports::{default_mcp_port, default_otlp_port};

fn default_mocks_enabled() -> bool {
    true
}

fn default_advanced_replay_enabled() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    /// User-selected desktop app icon. Applied to the macOS Dock at launch.
    #[serde(default)]
    pub app_icon: AppIconPreference,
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
            app_icon: AppIconPreference::default(),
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

#[cfg(test)]
mod tests {
    use super::AppSettings;
    use crate::app_icon::AppIconPreference;

    #[test]
    fn legacy_capture_field_is_ignored_and_not_reserialized() {
        let settings: AppSettings = serde_json::from_str(
            r#"{
                "captureMessages": "off",
                "truncateCharsPerMessage": 512,
                "otlpPort": 17418,
                "mcpPort": 17419,
                "mocksEnabled": true,
                "advancedReplayEnabled": true
            }"#,
        )
        .expect("legacy settings should still load");

        let serialized = serde_json::to_value(&settings).expect("serialize settings");
        assert!(serialized.get("captureMessages").is_none());
        assert_eq!(serialized["truncateCharsPerMessage"], 512);
        assert_eq!(settings.app_icon, AppIconPreference::Dark);
    }

    #[test]
    fn app_icon_round_trips_and_defaults_for_existing_settings() {
        let settings = AppSettings {
            app_icon: AppIconPreference::Light,
            ..AppSettings::default()
        };
        let raw = serde_json::to_string(&settings).unwrap();
        let decoded: AppSettings = serde_json::from_str(&raw).unwrap();
        assert_eq!(decoded.app_icon, AppIconPreference::Light);
    }
}
