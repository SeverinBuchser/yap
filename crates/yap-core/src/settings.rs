//! yap's Settings (#13): the font, its size, the zoom, the default Agent, the Theme and whether to check for updates, from your
//! `settings.json`, with what a Workspace file sets over them key by key.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::jsonc;
use crate::theme::{self, ThemeSetting};

/// How much one step zooms, in percent.
const ZOOM_STEP: f64 = 10.0;

/// The smallest and largest zoom, in percent.
const ZOOM_RANGE: std::ops::RangeInclusive<f64> = 50.0..=200.0;

/// The font sizes that still draw a usable terminal.
const FONT_SIZES: std::ops::RangeInclusive<f64> = 4.0..=100.0;

/// The Settings as they apply now.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// The font of Terminals and all other monospaced text.
    pub font_family: String,
    /// The font size of Terminals.
    pub font_size: f64,
    /// The window's zoom, in percent.
    pub zoom: f64,
    /// The Agent a Prompt starts when none runs: a command name.
    pub default_agent: String,
    /// Whether the app looks for a newer release, at launch and daily (ADR 0010). Only your
    /// `settings.json` sets it: a Workspace file can't.
    pub check_for_updates: bool,
    /// Which Theme the window wears: a name, or one for light and one for dark (ADR 0011).
    pub theme: ThemeSetting,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            font_family: "Menlo".to_owned(),
            font_size: 13.0,
            zoom: 100.0,
            default_agent: "claude".to_owned(),
            check_for_updates: true,
            theme: ThemeSetting::default(),
        }
    }
}

/// What one file sets: your `settings.json`, or a Workspace file.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Layer {
    font_family: Option<String>,
    font_size: Option<f64>,
    zoom: Option<f64>,
    default_agent: Option<String>,
    theme: Option<ThemeSetting>,
    /// Set by your settings file only (`parse`): a Workspace file's Layer never holds it.
    check_for_updates: Option<bool>,
    /// What it holds under the other top-level keys: Plugins' settings, by the Plugin's name (ADR
    /// 0020). Not checked here, as only a Plugin's declaration says what its settings take.
    pub(crate) plugins: Map<String, Value>,
}

/// The keys of a Layer in the file it's read from.
pub(crate) const KEYS: &[&str] = &["font", "zoom", "defaultAgent", "theme"];

/// Every top-level key of your settings file or a Workspace file that is yap's own. A Plugin's
/// settings go at the top level under its name, so no Plugin can be named one of these (ADR 0020).
pub(crate) const FILE_KEYS: &[&str] =
    &["font", "zoom", "defaultAgent", "theme", "checkForUpdates", "folders", "environment", "ignore"];

impl Layer {
    /// What `get` finds under each key. A bad value sets nothing, and `problems` says so.
    pub(crate) fn read<'a>(get: impl Fn(&str) -> Option<&'a Value>, problems: &mut Vec<String>) -> Self {
        let font = get("font").and_then(|font| {
            let object = font.as_object();
            if object.is_none() {
                problems.push(format!("font should be an object such as {{ \"size\": 14 }}, not {font}"));
            }
            object
        });
        let font = |key: &str| font.and_then(|font| font.get(key));
        let mut number = |key: &str, value: Option<&Value>, range: &std::ops::RangeInclusive<f64>| {
            let value = value?;
            let number = value.as_f64().filter(|n| range.contains(n));
            if number.is_none() {
                problems.push(format!(
                    "{key} should be a number from {} to {}, not {value}",
                    range.start(),
                    range.end()
                ));
            }
            number
        };
        let font_size = number("font.size", font("size"), &FONT_SIZES);
        let zoom = number("zoom", get("zoom"), &ZOOM_RANGE);
        let mut text = |key: &str, value: Option<&Value>, what: &str, good: fn(&str) -> bool| {
            let value = value?;
            let text = value.as_str().filter(|text| good(text));
            if text.is_none() {
                problems.push(format!("{key} should be {what}, not {value}"));
            }
            text.map(str::to_owned)
        };
        let named = |name: &str| !name.trim().is_empty() && !name.contains(char::is_control);
        let command = |name: &str| !name.is_empty() && !name.contains(char::is_whitespace) && !name.starts_with('-');
        Self {
            font_size,
            zoom,
            font_family: text("font.family", font("family"), "the name of a font", named),
            default_agent: text("defaultAgent", get("defaultAgent"), "a command name, without flags", command),
            theme: theme::read_setting(get("theme"), problems),
            check_for_updates: None,
            plugins: Map::new(),
        }
    }

    /// The Settings with this Layer over `below`, as a Workspace file sets them: not
    /// `check_for_updates`, which updates the whole app and so is yours alone (ADR 0010).
    pub(crate) fn over(&self, below: Settings) -> Settings {
        Settings {
            check_for_updates: below.check_for_updates,
            font_family: self.font_family.clone().unwrap_or(below.font_family),
            font_size: self.font_size.unwrap_or(below.font_size),
            zoom: self.zoom.unwrap_or(below.zoom),
            default_agent: self.default_agent.clone().unwrap_or(below.default_agent),
            theme: self.theme.clone().unwrap_or(below.theme),
        }
    }
}

impl Layer {
    /// The Settings with your settings file's Layer over `below`: all of them.
    pub(crate) fn over_as_yours(&self, below: Settings) -> Settings {
        Settings { check_for_updates: self.check_for_updates.unwrap_or(below.check_for_updates), ..self.over(below) }
    }
}

/// The values among `all`, a file's yap settings by key, that could be a Plugin's settings: those
/// under a key that isn't yap's own.
pub(crate) fn plugin_objects<'a>(all: impl IntoIterator<Item = (&'a str, &'a Value)>) -> Map<String, Value> {
    let could = |key: &str| !FILE_KEYS.contains(&key) && !key.contains('.');
    all.into_iter().filter(|(key, _)| could(key)).map(|(key, value)| (key.to_owned(), value.clone())).collect()
}

/// What a settings file's `text` sets, and the bad values in it; or why it can't be read at all.
pub(crate) fn parse(text: &str) -> Result<(Layer, Vec<String>), String> {
    let object = jsonc::parse_object(text)?;
    let mut problems = Vec::new();
    let mut layer = Layer::read(|key| object.get(key), &mut problems);
    layer.check_for_updates = object.get("checkForUpdates").and_then(|value| {
        let on = value.as_bool();
        if on.is_none() {
            problems.push(format!("checkForUpdates should be true or false, not {value}"));
        }
        on
    });
    layer.plugins = plugin_objects(object.iter().map(|(key, value)| (key.as_str(), value)));
    Ok((layer, problems))
}

/// Where your Settings are: the file `YAP_SETTINGS` names, else `yap/settings.json` in the config
/// folder, or `yap-dev/settings.json` for a `debug` build. The config folder is `~/.config` on macOS,
/// and on Linux `$XDG_CONFIG_HOME` (when it's an absolute path), else `~/.config`.
pub fn settings_file(debug: bool, env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    if let Some(file) = env("YAP_SETTINGS").filter(|f| !f.is_empty()) {
        return Some(PathBuf::from(file));
    }
    let config = xdg_folder(&env, "XDG_CONFIG_HOME", ".config")?;
    Some(config.join(if debug { "yap-dev" } else { "yap" }).join("settings.json"))
}

/// Whether yap looks for updates, as your settings `file` says (ADR 0010): it's yours alone, so no
/// window is needed to tell. On when there's no file, or it can't be read.
pub fn checks_for_updates(file: Option<&Path>) -> bool {
    let layer = file.and_then(|file| std::fs::read_to_string(file).ok()).and_then(|text| parse(&text).ok());
    layer.and_then(|(layer, _)| layer.check_for_updates).unwrap_or(true)
}

/// The folder the variable `xdg` names on Linux when it's an absolute path (the spec ignores a
/// relative one, as `dirs` does), else `fallback` in the home folder. macOS ignores `xdg`.
pub(crate) fn xdg_folder(env: &impl Fn(&str) -> Option<String>, xdg: &str, fallback: &str) -> Option<PathBuf> {
    let named = env(xdg).map(PathBuf::from).filter(|dir| cfg!(target_os = "linux") && dir.is_absolute());
    named.or_else(|| Some(Path::new(&env("HOME")?).join(fallback)))
}

/// Creates the settings file `file`, setting nothing, unless it's there already: yap never changes
/// one that is.
pub fn create_settings(file: &Path) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    match std::fs::OpenOptions::new().write(true).create_new(true).open(file) {
        Ok(mut new) => std::io::Write::write_all(&mut new, b"{}\n"),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e),
    }
}

/// The zoom `steps` steps in (or out, when negative) from `zoom`, in percent.
pub fn step_zoom(zoom: f64, steps: i32) -> f64 {
    (zoom + f64::from(steps) * ZOOM_STEP).clamp(*ZOOM_RANGE.start(), *ZOOM_RANGE.end())
}
