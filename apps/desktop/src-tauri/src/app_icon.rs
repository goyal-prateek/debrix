use serde::{Deserialize, Serialize};

#[cfg(target_os = "macos")]
use objc2::{rc::Retained, AllocAnyThread, MainThreadMarker};
#[cfg(target_os = "macos")]
use objc2_app_kit::{NSApplication, NSImage};
#[cfg(target_os = "macos")]
use objc2_foundation::NSData;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppIconPreference {
    Light,
    #[default]
    Dark,
}

#[cfg(target_os = "macos")]
fn image_for(preference: AppIconPreference) -> Result<Retained<NSImage>, String> {
    const LIGHT_ICON: &[u8] =
        include_bytes!("../../../../packages/design-system/assets/debrix-logo-light.svg");
    const DARK_ICON: &[u8] =
        include_bytes!("../../../../packages/design-system/assets/debrix-logo-dark.svg");

    let bytes = match preference {
        AppIconPreference::Light => LIGHT_ICON,
        AppIconPreference::Dark => DARK_ICON,
    };
    let data = NSData::with_bytes(bytes);
    NSImage::initWithData(NSImage::alloc(), &data)
        .ok_or_else(|| "macOS could not decode the selected app icon".to_string())
}

#[cfg(target_os = "macos")]
pub fn apply(preference: AppIconPreference) -> Result<(), String> {
    let marker = MainThreadMarker::new()
        .ok_or_else(|| "the macOS app icon must be changed on the main thread".to_string())?;
    let image = image_for(preference)?;
    let app = NSApplication::sharedApplication(marker);

    unsafe { app.setApplicationIconImage(Some(&image)) };
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn apply(_preference: AppIconPreference) -> Result<(), String> {
    Err("custom app icons are currently supported on macOS only".to_string())
}

#[cfg(test)]
mod tests {
    use super::AppIconPreference;

    #[test]
    fn preference_uses_stable_lowercase_values() {
        assert_eq!(
            serde_json::to_string(&AppIconPreference::Light).unwrap(),
            r#""light""#
        );
        assert_eq!(
            serde_json::from_str::<AppIconPreference>(r#""dark""#).unwrap(),
            AppIconPreference::Dark
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_decodes_both_shared_svg_icons() {
        super::image_for(AppIconPreference::Light).unwrap();
        super::image_for(AppIconPreference::Dark).unwrap();
    }
}
