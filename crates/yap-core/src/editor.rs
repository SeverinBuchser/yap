//! Opening a file in the user's text editor, which is how the Settings are edited.

use std::ffi::OsString;
use std::path::Path;

/// The commands that open `file` in a text editor, to try in order until one succeeds.
///
/// macOS has one: `open -t`. Linux first launches `default_text_app` (the desktop entry
/// `xdg-mime query default text/plain` names, `None` when there's none) with `gtk-launch`, since
/// `xdg-open` often picks a browser for a `.json` file; then it falls back to `xdg-open`.
pub fn text_editor_commands(file: &Path, default_text_app: Option<&str>) -> Vec<Vec<OsString>> {
    let command = |words: &[&str]| -> Vec<OsString> {
        words.iter().map(OsString::from).chain([file.as_os_str().to_owned()]).collect()
    };
    if cfg!(target_os = "macos") {
        return vec![command(&["/usr/bin/open", "-t"])];
    }
    let app = default_text_app.map(str::trim).filter(|app| !app.is_empty());
    app.map(|app| command(&["gtk-launch", app])).into_iter().chain([command(&["xdg-open"])]).collect()
}
