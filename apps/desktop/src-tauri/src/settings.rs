//! App settings (storage, privacy, mocks, replay, and listen ports).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::app_icon::AppIconPreference;
use crate::ports::{default_mcp_port, default_otlp_port};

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

#[derive(Debug, Clone, Serialize)]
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
    pub mocks_enabled: bool,
    /// Pro surface: allow Mode B (`with_llm`) Deterministic Replay.
    /// Default true until Phase 7 paywall; when false UI only offers tools_only.
    pub advanced_replay_enabled: bool,
    /// Default-on product analytics. Existing explicit opt-outs are preserved.
    pub product_analytics_enabled: bool,
    /// Default-on sanitized crash reporting. Existing explicit opt-outs are preserved.
    pub crash_reporting_enabled: bool,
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
            product_analytics_enabled: true,
            crash_reporting_enabled: true,
            onboarding_completed_version: 0,
            onboarding_step: OnboardingStep::Privacy,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct AppSettingsWire {
    app_icon: AppIconPreference,
    truncate_chars_per_message: Option<usize>,
    otlp_port: Option<u16>,
    mcp_port: Option<u16>,
    mocks_enabled: Option<bool>,
    advanced_replay_enabled: Option<bool>,
    product_analytics_enabled: Option<bool>,
    crash_reporting_enabled: Option<bool>,
    product_analytics_consent: Option<ConsentState>,
    crash_reporting_consent: Option<ConsentState>,
    onboarding_completed_version: u32,
    onboarding_step: OnboardingStep,
}

impl<'de> Deserialize<'de> for AppSettings {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let wire = AppSettingsWire::deserialize(deserializer)?;
        let defaults = Self::default();
        Ok(Self {
            app_icon: wire.app_icon,
            truncate_chars_per_message: wire
                .truncate_chars_per_message
                .unwrap_or(defaults.truncate_chars_per_message),
            otlp_port: wire.otlp_port.unwrap_or(defaults.otlp_port),
            mcp_port: wire.mcp_port.unwrap_or(defaults.mcp_port),
            mocks_enabled: wire.mocks_enabled.unwrap_or(defaults.mocks_enabled),
            advanced_replay_enabled: wire
                .advanced_replay_enabled
                .unwrap_or(defaults.advanced_replay_enabled),
            product_analytics_enabled: wire.product_analytics_enabled.unwrap_or(!matches!(
                wire.product_analytics_consent,
                Some(ConsentState::Denied)
            )),
            crash_reporting_enabled: wire.crash_reporting_enabled.unwrap_or(!matches!(
                wire.crash_reporting_consent,
                Some(ConsentState::Denied)
            )),
            onboarding_completed_version: wire.onboarding_completed_version,
            onboarding_step: match wire.onboarding_step {
                OnboardingStep::Consent => OnboardingStep::PythonSdk,
                step => step,
            },
        })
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
        load_settings, save_settings, AppSettings, OnboardingStep, CURRENT_ONBOARDING_VERSION,
    };
    use crate::app_icon::AppIconPreference;
    use std::fs;
    use tempfile::tempdir;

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
        assert!(settings.product_analytics_enabled);
        assert!(settings.crash_reporting_enabled);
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
    fn privacy_settings_round_trip_without_legacy_consent_fields() {
        let settings = AppSettings {
            product_analytics_enabled: true,
            crash_reporting_enabled: false,
            ..AppSettings::default()
        };
        let raw = serde_json::to_string(&settings).unwrap();
        let decoded: AppSettings = serde_json::from_str(&raw).unwrap();
        assert!(decoded.product_analytics_enabled);
        assert!(!decoded.crash_reporting_enabled);
        assert!(!raw.contains("Consent"));
        assert!(!raw.contains("installation"));
        assert!(!raw.contains("account"));
    }

    #[test]
    fn legacy_consent_migrates_unset_and_granted_on_but_preserves_denied() {
        for (legacy, expected) in [("UNSET", true), ("GRANTED", true), ("DENIED", false)] {
            let raw = format!(
                r#"{{"productAnalyticsConsent":"{legacy}","crashReportingConsent":"{legacy}"}}"#
            );
            let decoded: AppSettings = serde_json::from_str(&raw).unwrap();
            assert_eq!(decoded.product_analytics_enabled, expected);
            assert_eq!(decoded.crash_reporting_enabled, expected);
        }
    }

    #[test]
    fn legacy_consent_onboarding_step_resumes_at_python_sdk() {
        let decoded: AppSettings = serde_json::from_str(
            r#"{"onboardingStep":"CONSENT","productAnalyticsConsent":"UNSET"}"#,
        )
        .unwrap();
        assert_eq!(decoded.onboarding_step, OnboardingStep::PythonSdk);
    }

    #[test]
    fn save_settings_atomically_replaces_the_previous_file() {
        let dir = tempdir().unwrap();
        save_settings(dir.path(), &AppSettings::default()).unwrap();

        let updated = AppSettings {
            product_analytics_enabled: false,
            ..AppSettings::default()
        };
        save_settings(dir.path(), &updated).unwrap();

        assert!(!load_settings(dir.path()).product_analytics_enabled);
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
