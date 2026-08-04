//! App settings use-cases.

use std::path::Path;

use crate::app_icon::AppIconPreference;
use crate::settings::{
    load_settings, save_settings, AppSettings, OnboardingStep, CURRENT_ONBOARDING_VERSION,
};

pub fn get(data_dir: &Path) -> AppSettings {
    load_settings(data_dir)
}

pub fn set_mocks_enabled(data_dir: &Path, enabled: bool) -> Result<AppSettings, String> {
    let mut settings = load_settings(data_dir);
    settings.mocks_enabled = enabled;
    save_settings(data_dir, &settings)?;
    println!("[debrix/mocks] master switch mocks_enabled={enabled}");
    Ok(settings)
}

pub fn set_app_icon(data_dir: &Path, app_icon: AppIconPreference) -> Result<AppSettings, String> {
    let mut settings = load_settings(data_dir);
    settings.app_icon = app_icon;
    save_settings(data_dir, &settings)?;
    Ok(settings)
}

pub fn set_product_analytics_enabled(
    data_dir: &Path,
    enabled: bool,
) -> Result<AppSettings, String> {
    let mut settings = load_settings(data_dir);
    settings.product_analytics_enabled = enabled;
    save_settings(data_dir, &settings)?;
    Ok(settings)
}

pub fn set_crash_reporting_enabled(data_dir: &Path, enabled: bool) -> Result<AppSettings, String> {
    let mut settings = load_settings(data_dir);
    settings.crash_reporting_enabled = enabled;
    save_settings(data_dir, &settings)?;
    Ok(settings)
}

pub fn advance_onboarding(
    data_dir: &Path,
    next_step: OnboardingStep,
) -> Result<AppSettings, String> {
    let mut settings = load_settings(data_dir);
    let valid = matches!(
        (settings.onboarding_step, next_step),
        (OnboardingStep::Privacy, OnboardingStep::PythonSdk)
            | (OnboardingStep::PythonSdk, OnboardingStep::Mcp)
            | (OnboardingStep::Mcp, OnboardingStep::Diagnostics)
            | (OnboardingStep::Diagnostics, OnboardingStep::Ready)
    ) || settings.onboarding_step == next_step;
    if !valid {
        return Err("ONBOARDING_TRANSITION_INVALID".to_string());
    }
    settings.onboarding_step = next_step;
    save_settings(data_dir, &settings)?;
    Ok(settings)
}

pub fn complete_onboarding(data_dir: &Path) -> Result<AppSettings, String> {
    let mut settings = load_settings(data_dir);
    if settings.onboarding_step != OnboardingStep::Ready {
        return Err("ONBOARDING_NOT_READY".to_string());
    }
    settings.onboarding_completed_version = CURRENT_ONBOARDING_VERSION;
    save_settings(data_dir, &settings)?;
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::{
        advance_onboarding, complete_onboarding, set_crash_reporting_enabled,
        set_product_analytics_enabled,
    };
    use crate::settings::{load_settings, OnboardingStep, CURRENT_ONBOARDING_VERSION};
    use tempfile::tempdir;

    #[test]
    fn analytics_and_crash_preferences_are_independent() {
        let dir = tempdir().unwrap();
        let analytics = set_product_analytics_enabled(dir.path(), false).unwrap();
        assert!(!analytics.product_analytics_enabled);
        assert!(analytics.crash_reporting_enabled);
        let crash = set_crash_reporting_enabled(dir.path(), false).unwrap();
        assert!(!crash.product_analytics_enabled);
        assert!(!crash.crash_reporting_enabled);
    }

    #[test]
    fn onboarding_is_ordered_and_resumable_without_a_consent_gate() {
        let dir = tempdir().unwrap();
        assert_eq!(
            advance_onboarding(dir.path(), OnboardingStep::Mcp).unwrap_err(),
            "ONBOARDING_TRANSITION_INVALID"
        );
        advance_onboarding(dir.path(), OnboardingStep::PythonSdk).unwrap();
        for step in [
            OnboardingStep::Mcp,
            OnboardingStep::Diagnostics,
            OnboardingStep::Ready,
        ] {
            advance_onboarding(dir.path(), step).unwrap();
            assert_eq!(load_settings(dir.path()).onboarding_step, step);
        }
        let completed = complete_onboarding(dir.path()).unwrap();
        assert_eq!(
            completed.onboarding_completed_version,
            CURRENT_ONBOARDING_VERSION
        );
        assert_eq!(completed.onboarding_step, OnboardingStep::Ready);
    }
}
