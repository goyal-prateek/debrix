//! App settings use-cases.

use std::path::Path;

use crate::app_icon::AppIconPreference;
use crate::settings::{
    load_settings, save_settings, AppSettings, ConsentState, OnboardingStep,
    CURRENT_ONBOARDING_VERSION,
};
use uuid::Uuid;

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

pub fn set_product_analytics_consent(
    data_dir: &Path,
    consent: ConsentState,
) -> Result<AppSettings, String> {
    let mut settings = load_settings(data_dir);
    settings.product_analytics_consent = consent;
    settings.telemetry_id = match consent {
        ConsentState::Granted => settings.telemetry_id.or_else(|| Some(Uuid::new_v4())),
        ConsentState::Unset | ConsentState::Denied => None,
    };
    save_settings(data_dir, &settings)?;
    Ok(settings)
}

pub fn set_crash_reporting_consent(
    data_dir: &Path,
    consent: ConsentState,
) -> Result<AppSettings, String> {
    let mut settings = load_settings(data_dir);
    settings.crash_reporting_consent = consent;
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
        (OnboardingStep::Privacy, OnboardingStep::Consent)
            | (OnboardingStep::Consent, OnboardingStep::PythonSdk)
            | (OnboardingStep::PythonSdk, OnboardingStep::Mcp)
            | (OnboardingStep::Mcp, OnboardingStep::Diagnostics)
            | (OnboardingStep::Diagnostics, OnboardingStep::Ready)
    ) || settings.onboarding_step == next_step;
    if !valid {
        return Err("ONBOARDING_TRANSITION_INVALID".to_string());
    }
    if next_step == OnboardingStep::PythonSdk
        && (settings.product_analytics_consent == ConsentState::Unset
            || settings.crash_reporting_consent == ConsentState::Unset)
    {
        return Err("ONBOARDING_CONSENT_REQUIRED".to_string());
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
    if settings.product_analytics_consent == ConsentState::Unset
        || settings.crash_reporting_consent == ConsentState::Unset
    {
        return Err("ONBOARDING_CONSENT_REQUIRED".to_string());
    }
    settings.onboarding_completed_version = CURRENT_ONBOARDING_VERSION;
    save_settings(data_dir, &settings)?;
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::{
        advance_onboarding, complete_onboarding, set_crash_reporting_consent,
        set_product_analytics_consent,
    };
    use crate::settings::{
        load_settings, ConsentState, OnboardingStep, CURRENT_ONBOARDING_VERSION,
    };
    use tempfile::tempdir;

    #[test]
    fn analytics_identity_only_exists_while_consent_is_granted() {
        let dir = tempdir().unwrap();
        let granted = set_product_analytics_consent(dir.path(), ConsentState::Granted).unwrap();
        let first_id = granted.telemetry_id.expect("granted consent creates an id");

        let granted_again =
            set_product_analytics_consent(dir.path(), ConsentState::Granted).unwrap();
        assert_eq!(granted_again.telemetry_id, Some(first_id));

        let denied = set_product_analytics_consent(dir.path(), ConsentState::Denied).unwrap();
        assert!(denied.telemetry_id.is_none());

        let regranted = set_product_analytics_consent(dir.path(), ConsentState::Granted).unwrap();
        assert_ne!(regranted.telemetry_id, Some(first_id));
    }

    #[test]
    fn crash_consent_never_creates_or_reuses_analytics_identity() {
        let dir = tempdir().unwrap();
        let granted = set_crash_reporting_consent(dir.path(), ConsentState::Granted).unwrap();
        assert_eq!(granted.crash_reporting_consent, ConsentState::Granted);
        assert!(granted.telemetry_id.is_none());

        let denied = set_crash_reporting_consent(dir.path(), ConsentState::Denied).unwrap();
        assert_eq!(denied.crash_reporting_consent, ConsentState::Denied);
        assert!(denied.telemetry_id.is_none());
    }

    #[test]
    fn onboarding_is_ordered_resumable_and_requires_explicit_consent() {
        let dir = tempdir().unwrap();
        assert_eq!(
            advance_onboarding(dir.path(), OnboardingStep::PythonSdk).unwrap_err(),
            "ONBOARDING_TRANSITION_INVALID"
        );
        advance_onboarding(dir.path(), OnboardingStep::Consent).unwrap();
        assert_eq!(
            advance_onboarding(dir.path(), OnboardingStep::PythonSdk).unwrap_err(),
            "ONBOARDING_CONSENT_REQUIRED"
        );
        set_product_analytics_consent(dir.path(), ConsentState::Denied).unwrap();
        set_crash_reporting_consent(dir.path(), ConsentState::Denied).unwrap();
        for step in [
            OnboardingStep::PythonSdk,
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
