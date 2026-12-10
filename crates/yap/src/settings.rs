//! The Tauri commands of the Settings Card (#23). The core decides what a change may be and writes
//! it (`OpenWorkspace`); the page only shows the Settings and sends each change back.

use serde_json::Value;

use yap_core::{SettingsScope, SettingsView};

use crate::windows::Win;

/// What the Settings Card shows: the Settings, what each file says, and the Themes.
#[tauri::command]
pub(crate) async fn settings_view(window: Win) -> Result<SettingsView, String> {
    Ok(window.open.settings_view())
}

/// Sets the Setting `key` in the file of `scope` to `value`, or removes it when `value` is null.
#[tauri::command]
pub(crate) async fn change_setting(
    window: Win,
    scope: SettingsScope,
    key: String,
    value: Option<Value>,
) -> Result<(), String> {
    window.open.change_setting(scope, &key, value).map_err(|e| e.to_string())
}

/// Removes every Setting from the file of `scope`.
#[tauri::command]
pub(crate) async fn reset_settings(window: Win, scope: SettingsScope) -> Result<(), String> {
    window.open.reset_settings(scope).map_err(|e| e.to_string())
}

/// The font families installed here, to suggest in the font field.
#[tauri::command]
pub(crate) async fn installed_fonts() -> Vec<String> {
    let run = |program: &str, args: &[&str]| {
        let out = std::process::Command::new(program).args(args).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    };
    yap_core::installed_fonts(cfg!(target_os = "macos"), run)
}
