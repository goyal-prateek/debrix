//! App settings use-cases.

use std::path::Path;

use crate::app_icon::AppIconPreference;
use crate::settings::{load_settings, save_settings, AppSettings};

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
