//! App settings use-cases.

use std::path::Path;

use crate::app_icon::AppIconPreference;
use crate::settings::{load_settings, save_settings, AppSettings, ConsentState};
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

#[cfg(test)]
mod tests {
    use super::set_product_analytics_consent;
    use crate::settings::ConsentState;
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
}
