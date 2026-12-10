//! The fonts installed on this machine, for the Settings Card to suggest in the font field.

use std::collections::BTreeSet;

/// What the macOS script prints: the names of the font families the system's font manager knows, as JSON.
const MACOS_SCRIPT: &str =
    "ObjC.import('AppKit'); JSON.stringify(ObjC.deepUnwrap($.NSFontManager.sharedFontManager.availableFontFamilies))";

/// The installed font families, sorted and without repeats. `run` runs a program with arguments and
/// gives what it printed, or `None` if it isn't there or failed: macOS asks `osascript` for its font
/// manager's families, Linux asks `fc-list`. Best effort: with neither, there are none, and the field
/// just suggests nothing.
pub fn installed_fonts(macos: bool, run: impl Fn(&str, &[&str]) -> Option<String>) -> Vec<String> {
    let families: Vec<String> = if macos {
        let printed = run("osascript", &["-l", "JavaScript", "-e", MACOS_SCRIPT]);
        printed.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
    } else {
        let printed = run("fc-list", &[":", "family"]).unwrap_or_default();
        // One line per font: its family names, comma separated, then `:` and what else was asked.
        let lines = printed.lines().filter_map(|line| line.split(':').next());
        lines.flat_map(|names| names.split(',')).map(|name| name.trim().to_owned()).collect()
    };
    let families: BTreeSet<String> = families.into_iter().filter(|name| !name.is_empty()).collect();
    families.into_iter().collect()
}
