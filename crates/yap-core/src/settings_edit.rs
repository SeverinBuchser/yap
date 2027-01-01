//! What the Settings Card shows of your settings file and the Workspace file, and the rules for
//! changing them (#23): which Settings there are, their defaults and descriptions, what a value may
//! be, and how one is set or removed in a file's JSON. Reading and writing the files is
//! `OpenWorkspace`'s.

use std::sync::OnceLock;

use regex::Regex;
use serde::Serialize;
use serde_json::{Map, Number, Value};

use crate::plugin::{PluginSetting, PluginSettings, SettingType};
use crate::settings::{Layer, Settings};
use crate::theme::Theme;

/// The Settings, by the key they have in a file: `font.size` is `size` in the `font` object.
pub(crate) const KEYS: &[&str] = &["font.family", "font.size", "zoom", "defaultAgent", "theme", "checkForUpdates"];

/// The Setting only your settings file sets.
pub(crate) const YOU_ONLY: &str = "checkForUpdates";

/// The top-level keys a Workspace file can set: the Settings' own, but not the one only you set.
fn workspace_top_keys() -> impl Iterator<Item = &'static str> {
    let top = |key: &&'static str| key.split('.').next().unwrap_or(key);
    let mut keys: Vec<&'static str> = KEYS.iter().filter(|key| **key != YOU_ONLY).map(top).collect();
    keys.dedup();
    keys.into_iter()
}

/// The docs the descriptions come from, so there's one place to write them.
const DOCS: &str = include_str!("../../../docs/settings.md");

/// Which file a change goes to: the one place the Settings Card writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingsScope {
    /// Your settings file.
    You,
    /// The window's Workspace file.
    Workspace,
}

/// Why a change to the Settings was refused.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    /// There's no settings file to write.
    #[error("there's no settings file: HOME isn't set")]
    NoSettingsFile,
    /// The window has no Workspace file: a single folder has none, and `yap save` makes one.
    #[error("this window has no Workspace file: `yap save` makes one")]
    NoWorkspaceFile,
    /// Not a Setting.
    #[error("{0} isn't a Setting")]
    Unknown(String),
    /// Only your settings file sets it.
    #[error("only your settings file sets {0}, not a Workspace file")]
    YouOnly(String),
    /// A value the Setting can't take.
    #[error("{0}")]
    Rejected(String),
    /// The file isn't JSON yap can rewrite, so it's left as it is.
    #[error("can't change {}: {message}; fix it in your editor first", file.display())]
    NotJson { file: std::path::PathBuf, message: String },
    /// The file can't be read or written.
    #[error("can't write {}: {message}", file.display())]
    Io { file: std::path::PathBuf, message: String },
}

/// One Setting, as the Card lists it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SettingInfo {
    /// Its key in the file: `font.size`, or for a Plugin's its name and key, `issues.forges`.
    pub key: String,
    /// What the Card calls a Plugin's setting; the Card has its own names for yap's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The values a Plugin's setting takes (ADR 0020); the Card knows what yap's take.
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<SettingType>,
    /// What it sets, from `docs/settings.md` or the Plugin's declaration, with `code` in backticks.
    pub description: String,
    /// What it is when no file sets it.
    pub default: Value,
    /// Whether only your settings file sets it.
    pub you_only: bool,
}

/// One Setting in one file.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SettingState {
    /// The Setting's key, as in `SettingInfo`.
    pub key: String,
    /// What the file says, bad or not; `None` when it doesn't.
    pub value: Option<Value>,
    /// What the Setting is in this scope: the file's good value, else what's below it.
    pub shown: Value,
    /// What's wrong with `value`, if anything.
    pub problem: Option<String>,
    /// Under You: the Workspace file sets it, so the window doesn't use yours.
    pub overridden: bool,
}

/// One file's Settings.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ScopeView {
    /// Where the file is.
    pub file: Option<String>,
    /// Why the Card can't change it: it isn't valid JSON, or can't be read.
    pub error: Option<String>,
    /// Each Setting in it, in the order of `SettingsView::settings`.
    pub values: Vec<SettingState>,
    /// The name of the Theme this scope's `theme` has the window wear now, as the system is.
    pub theme_in_use: String,
}

/// Everything the Settings Card shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SettingsView {
    /// Each Setting, with its default and description.
    pub settings: Vec<SettingInfo>,
    /// What your settings file says.
    pub you: ScopeView,
    /// `None` unless the window has a Workspace file.
    pub workspace: Option<ScopeView>,
    /// Every Theme, to pick from and preview.
    pub themes: Vec<Theme>,
    /// The light Theme `theme` names when it names none for light.
    pub default_light: String,
    /// The dark Theme `theme` names when it names none for dark.
    pub default_dark: String,
    /// What the Card says above the Settings: why a Plugin's aren't among them.
    pub notes: Vec<String>,
}

/// The Settings as the Card lists them: yap's own, then those the Plugins `declared`.
pub(crate) fn infos(declared: &[PluginSettings]) -> Vec<SettingInfo> {
    let yaps = KEYS.iter().map(|key| SettingInfo {
        key: (*key).to_owned(),
        title: None,
        kind: None,
        description: description(key),
        default: default_value(key),
        you_only: *key == YOU_ONLY,
    });
    let plugins = plugin_keys(declared).map(|(key, setting)| SettingInfo {
        key,
        title: Some(setting.title.clone()),
        kind: Some(setting.kind.clone()),
        description: setting.description.clone(),
        default: setting.default.clone(),
        you_only: setting.you_only,
    });
    yaps.chain(plugins).collect()
}

/// Each setting of the Plugins `declared`, with its key as the Card knows it: `issues.forges`.
fn plugin_keys(declared: &[PluginSettings]) -> impl Iterator<Item = (String, &PluginSetting)> {
    declared.iter().flat_map(|of| of.settings.iter().map(move |s| (format!("{}.{}", of.plugin, s.key), s)))
}

/// The Plugin's setting the Card knows as `key`, if one is declared.
pub(crate) fn plugin_setting<'a>(declared: &'a [PluginSettings], key: &str) -> Option<&'a PluginSetting> {
    plugin_keys(declared).find(|(name, _)| name == key).map(|(_, setting)| setting)
}

/// What's wrong with `value` as the Plugin's setting `key`, which it doesn't fit.
pub(crate) fn misfit(key: &str, setting: &PluginSetting, value: &Value) -> String {
    format!("{key} should be {}, not {value}", setting.kind.what())
}

/// What the Setting `key`, yap's own or a Plugin's, is when nothing sets it.
pub(crate) fn default_of(declared: &[PluginSettings], key: &str) -> Value {
    plugin_setting(declared, key).map_or_else(|| default_value(key), |setting| setting.default.clone())
}

/// What the Setting `key` is when nothing sets it.
pub(crate) fn default_value(key: &str) -> Value {
    let default = Settings::default();
    match key {
        "font.family" => default.font_family.into(),
        "font.size" => number(default.font_size),
        "zoom" => number(default.zoom),
        "defaultAgent" => default.default_agent.into(),
        "theme" => crate::theme::DEFAULT_THEME.into(),
        YOU_ONLY => default.check_for_updates.into(),
        // Every key in `KEYS` is named above; a key that isn't one has no default.
        _ => Value::Null,
    }
}

fn number(n: f64) -> Value {
    normal(&Value::from(n))
}

/// The largest magnitude up to which a whole number is exactly an `i64` and an `f64` both: past it
/// `normal` leaves the number alone.
const EXACT_WHOLE: f64 = 1e15;

/// `value` with a whole number written as one: `13`, not `13.0`.
pub(crate) fn normal(value: &Value) -> Value {
    match value.as_f64() {
        Some(n) if n.fract() == 0.0 && n.abs() < EXACT_WHOLE => Value::Number(Number::from(n as i64)),
        _ => value.clone(),
    }
}

/// Whether `a` and `b` are the same Setting value.
pub(crate) fn same(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(a), Some(b)) => a == b,
        _ => a == b,
    }
}

/// The description of `key` in `docs/settings.md`'s table, links turned into their text.
fn description(key: &str) -> String {
    static LINK: OnceLock<Regex> = OnceLock::new();
    let link = LINK.get_or_init(|| Regex::new(r"\[([^\]]*)\]\([^)]*\)").expect("the link pattern is valid"));
    let wanted = format!("`{key}`");
    let row = DOCS.lines().filter(|line| line.starts_with("| `")).find_map(|line| {
        let cells: Vec<&str> = line.trim().trim_matches('|').split('|').map(str::trim).collect();
        (cells.first() == Some(&wanted.as_str())).then(|| cells.get(2).copied().unwrap_or_default().to_owned())
    });
    link.replace_all(&row.unwrap_or_default(), "$1").into_owned()
}

/// The value of `key` in `map`, where `font.size` is in the `font` object.
pub(crate) fn get_in<'a>(map: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    match key.split_once('.') {
        Some((group, child)) => map.get(group)?.get(child),
        None => map.get(key),
    }
}

/// Sets `key` in `map` to `value`, or removes it when `None`, each key written with `prefix` before
/// it. A new key goes last; the others keep their place. A `font` object left empty goes too.
pub(crate) fn set_in(map: &mut Map<String, Value>, prefix: &str, key: &str, value: Option<Value>) {
    let Some((group, child)) = key.split_once('.') else {
        let top = format!("{prefix}{key}");
        match value {
            Some(value) => drop(map.insert(top, value)),
            None => drop(map.shift_remove(&top)),
        }
        return;
    };
    let top = format!("{prefix}{group}");
    let Some(value) = value else {
        if let Some(Value::Object(group)) = map.get_mut(&top) {
            group.shift_remove(child);
            if group.is_empty() {
                map.shift_remove(&top);
            }
        }
        return;
    };
    let slot = map.entry(top).or_insert_with(|| Value::Object(Map::new()));
    // A `font` that isn't an object was a bad value: it's replaced.
    if !slot.is_object() {
        *slot = Value::Object(Map::new());
    }
    if let Value::Object(group) = slot {
        group.insert(child.to_owned(), value);
    }
}

/// Removes every Setting a Workspace file can set from `map`, written with `prefix`, and the
/// settings of the Plugins `declared`. Other keys stay, a Plugin's that isn't installed among them.
pub(crate) fn clear_workspace(map: &mut Map<String, Value>, prefix: &str, declared: &[PluginSettings]) {
    for key in workspace_top_keys() {
        map.shift_remove(&format!("{prefix}{key}"));
    }
    for (key, _) in plugin_keys(declared) {
        let top = format!("{prefix}{}", key.split('.').next().unwrap_or(&key));
        // What isn't an object holds no settings, only a bad value of all of them.
        if map.get(&top).is_some_and(|value| !value.is_object()) {
            map.shift_remove(&top);
        }
        set_in(map, prefix, &key, None);
    }
}

/// The Settings in `map`, whose keys start with `prefix`, as a settings file holds them.
pub(crate) fn unprefixed(map: &Map<String, Value>, prefix: &str) -> Map<String, Value> {
    map.iter().filter_map(|(key, value)| Some((key.strip_prefix(prefix)?.to_owned(), value.clone()))).collect()
}

/// What's wrong with the Settings in `raw`, as a file holds them, per key.
fn problems(raw: &Map<String, Value>, you: bool) -> Vec<String> {
    let mut problems = Vec::new();
    Layer::read(|key| raw.get(key), &mut problems);
    if you && let Some(value) = raw.get(YOU_ONLY).filter(|value| !value.is_boolean()) {
        problems.push(format!("{YOU_ONLY} should be true or false, not {value}"));
    }
    problems
}

/// Why `value` can't be the Setting `key`, if it can't.
pub(crate) fn check(key: &str, value: &Value) -> Result<(), String> {
    let mut raw = Map::new();
    set_in(&mut raw, "", key, Some(value.clone()));
    match problems(&raw, true).as_slice() {
        [] => Ok(()),
        found => Err(found.join("; ")),
    }
}

/// Each Setting in the file whose Settings are `raw` (see `unprefixed`). What the file doesn't say
/// well is `below(key)`: the scope under it. `you` says whether it's your settings file.
pub(crate) fn states(
    raw: &Map<String, Value>,
    you: bool,
    declared: &[PluginSettings],
    below: impl Fn(&str) -> Value,
) -> Vec<SettingState> {
    let found = problems(raw, you);
    let plugins = plugin_keys(declared).filter(|(_, setting)| you || !setting.you_only).map(|(key, setting)| {
        let name = key.split('.').next().unwrap_or(&key);
        let value = get_in(raw, &key).cloned();
        let problem = match raw.get(name) {
            Some(object) if !object.is_object() => Some(format!("{name} should be an object, not {object}")),
            _ => value.as_ref().filter(|v| !setting.kind.fits(v)).map(|v| misfit(&key, setting, v)),
        };
        let shown = match (&value, &problem) {
            (Some(value), None) => value.clone(),
            _ => below(&key),
        };
        SettingState { key, value, shown, problem, overridden: false }
    });
    KEYS.iter()
        .filter(|key| you || **key != YOU_ONLY)
        .map(|key| {
            let value = get_in(raw, key).cloned();
            // A `font` that isn't an object is said for both of its keys.
            let problem = found
                .iter()
                .find(|p| p.starts_with(&format!("{key} ")) || (key.starts_with("font.") && p.starts_with("font ")))
                .cloned();
            let shown = match (&value, &problem) {
                (Some(value), None) => value.clone(),
                _ => below(key),
            };
            SettingState { key: (*key).to_owned(), value, shown, problem, overridden: false }
        })
        .chain(plugins)
        .collect()
}

/// A scope that can't be read: no Setting is set in it.
pub(crate) fn unreadable(
    file: Option<String>,
    error: String,
    you: bool,
    declared: &[PluginSettings],
    below: impl Fn(&str) -> Value,
) -> ScopeView {
    let values = states(&Map::new(), you, declared, below);
    ScopeView { file, error: Some(error), values, theme_in_use: String::new() }
}
