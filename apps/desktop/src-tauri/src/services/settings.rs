//! App settings use-cases (capture policy, mock master switch).

use std::path::Path;

use crate::settings::{
    load_settings, save_settings, AppSettings, CaptureMessages,
};

pub fn get(data_dir: &Path) -> AppSettings {
    load_settings(data_dir)
}

pub fn set_capture_policy(data_dir: &Path, mode: &str) -> Result<AppSettings, String> {
    let capture = CaptureMessages::parse(mode).ok_or_else(|| {
        format!("invalid capture mode '{mode}' (expected full|preview|off)")
    })?;
    let mut settings = load_settings(data_dir);
    settings.capture_messages = capture;
    save_settings(data_dir, &settings)?;
    Ok(settings)
}

pub fn set_mocks_enabled(data_dir: &Path, enabled: bool) -> Result<AppSettings, String> {
    let mut settings = load_settings(data_dir);
    settings.mocks_enabled = enabled;
    save_settings(data_dir, &settings)?;
    println!("[debrix/mocks] master switch mocks_enabled={enabled}");
    Ok(settings)
}
