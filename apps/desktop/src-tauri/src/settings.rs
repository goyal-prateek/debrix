//! App settings (storage, privacy, mocks, replay, and listen ports).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::app_icon::AppIconPreference;
use crate::ports::{default_mcp_port, default_otlp_port};

fn default_mocks_enabled() -> bool {
    true
}

fn default_advanced_replay_enabled() -> bool {
    true
}

pub const CURRENT_ONBOARDING_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConsentState {
    #[default]
    Unset,
    Granted,
    Denied,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OnboardingStep {
    #[default]
    Privacy,
    Consent,
    PythonSdk,
    Mcp,
    Diagnostics,
    Ready,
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
    /// Explicit, default-off consent for anonymous product analytics.
    #[serde(default)]
    pub product_analytics_consent: ConsentState,
    /// Explicit, default-off consent for privacy-safe crash reports.
    #[serde(default)]
    pub crash_reporting_consent: ConsentState,
    /// Analytics-only random identity. Never shared with Gate or account state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub telemetry_id: Option<Uuid>,
    /// Version of the onboarding contract that is durably complete.
    #[serde(default)]
    pub onboarding_completed_version: u32,
    /// Furthest safe step reached in the current onboarding contract.
    #[serde(default)]
    pub onboarding_step: OnboardingStep,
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
            product_analytics_consent: ConsentState::Unset,
            crash_reporting_consent: ConsentState::Unset,
            telemetry_id: None,
            onboarding_completed_version: 0,
            onboarding_step: OnboardingStep::Privacy,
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
    fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let raw = serde_json::to_vec_pretty(settings).map_err(|e| e.to_string())?;
    let temp_path = data_dir.join(format!(".settings.{}.tmp", Uuid::new_v4()));

    let result = (|| -> Result<(), String> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
            .map_err(|e| e.to_string())?;
        file.write_all(&raw).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        fs::rename(&temp_path, &path).map_err(|e| e.to_string())?;
        fs::File::open(data_dir)
            .and_then(|directory| directory.sync_all())
            .map_err(|e| e.to_string())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{
        load_settings, save_settings, AppSettings, ConsentState, OnboardingStep,
        CURRENT_ONBOARDING_VERSION,
    };
    use crate::app_icon::AppIconPreference;
    use std::fs;
    use tempfile::tempdir;
    use uuid::Uuid;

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
        assert_eq!(settings.product_analytics_consent, ConsentState::Unset);
        assert_eq!(settings.crash_reporting_consent, ConsentState::Unset);
        assert!(settings.telemetry_id.is_none());
        assert_eq!(settings.onboarding_completed_version, 0);
        assert_eq!(settings.onboarding_step, OnboardingStep::Privacy);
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

    #[test]
    fn privacy_settings_round_trip_without_forensic_identifiers() {
        let telemetry_id = Uuid::new_v4();
        let settings = AppSettings {
            product_analytics_consent: ConsentState::Granted,
            crash_reporting_consent: ConsentState::Denied,
            telemetry_id: Some(telemetry_id),
            ..AppSettings::default()
        };
        let raw = serde_json::to_string(&settings).unwrap();
        let decoded: AppSettings = serde_json::from_str(&raw).unwrap();
        assert_eq!(decoded.product_analytics_consent, ConsentState::Granted);
        assert_eq!(decoded.crash_reporting_consent, ConsentState::Denied);
        assert_eq!(decoded.telemetry_id, Some(telemetry_id));
        assert!(!raw.contains("installation"));
        assert!(!raw.contains("account"));
    }

    #[test]
    fn save_settings_atomically_replaces_the_previous_file() {
        let dir = tempdir().unwrap();
        save_settings(dir.path(), &AppSettings::default()).unwrap();

        let updated = AppSettings {
            product_analytics_consent: ConsentState::Denied,
            ..AppSettings::default()
        };
        save_settings(dir.path(), &updated).unwrap();

        assert_eq!(
            load_settings(dir.path()).product_analytics_consent,
            ConsentState::Denied
        );
        let temporary_files = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
            .count();
        assert_eq!(temporary_files, 0);
    }

    #[test]
    fn onboarding_progress_is_versioned_and_defaults_safely_for_existing_settings() {
        let legacy: AppSettings = serde_json::from_str(
            r#"{
              "truncateCharsPerMessage": 512,
              "otlpPort": 17418,
              "mcpPort": 17419
            }"#,
        )
        .unwrap();
        assert_eq!(legacy.onboarding_completed_version, 0);
        assert_eq!(legacy.onboarding_step, OnboardingStep::Privacy);

        let completed = AppSettings {
            onboarding_completed_version: CURRENT_ONBOARDING_VERSION,
            onboarding_step: OnboardingStep::Ready,
            ..AppSettings::default()
        };
        let decoded: AppSettings =
            serde_json::from_str(&serde_json::to_string(&completed).unwrap()).unwrap();
        assert_eq!(
            decoded.onboarding_completed_version,
            CURRENT_ONBOARDING_VERSION
        );
        assert_eq!(decoded.onboarding_step, OnboardingStep::Ready);
    }
}
