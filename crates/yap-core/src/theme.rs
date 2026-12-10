//! Themes (#22, ADR 0011): sets of colours made for light or for dark, the built-in Aura Dark and
//! Aura Light, the ones in your `themes/` folder, and how the `theme` Setting picks one.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::Serialize;
use serde_json::Value;

use crate::jsonc;

/// The theme file that comes with yap.
const BUILT_IN: &str = include_str!("../themes/aura.json");

/// The Theme the `theme` Setting names when it names none: yap's look before Themes.
pub const DEFAULT_THEME: &str = "Aura Dark";

/// The light Theme `mode` picks when the Setting names none for light.
const DEFAULT_LIGHT: &str = "Aura Light";

/// Every colour a Theme sets, in the order `docs/themes.md` lists them: dotted for the groups.
pub const COLORS: &[&str] = &[
    "background",
    "canvas",
    "panel",
    "raised",
    "border",
    "cardBorder",
    "text",
    "textDim",
    "textMuted",
    "textFaint",
    "prose",
    "onAccent",
    "accent",
    "highlight",
    "success",
    "warning",
    "info",
    "error",
    "wash",
    "shadow",
    "tooltip",
    "onTooltip",
    "findMatch",
    "checkerA",
    "checkerB",
    "paper",
    "terminal.foreground",
    "terminal.background",
    "terminal.cursor",
    "terminal.cursorAccent",
    "terminal.selection",
    "terminal.black",
    "terminal.red",
    "terminal.green",
    "terminal.yellow",
    "terminal.blue",
    "terminal.magenta",
    "terminal.cyan",
    "terminal.white",
    "terminal.brightBlack",
    "terminal.brightRed",
    "terminal.brightGreen",
    "terminal.brightYellow",
    "terminal.brightBlue",
    "terminal.brightMagenta",
    "terminal.brightCyan",
    "terminal.brightWhite",
    "syntax.keyword",
    "syntax.string",
    "syntax.comment",
    "syntax.number",
    "syntax.type",
    "syntax.attribute",
    "syntax.heading",
    "syntax.meta",
];

/// What a short colour's digit is multiplied by to make its byte: `#f` is `#ff`, and 0xf * 17 is 0xff.
const SHORTHAND_DIGIT: u8 = 17;

/// The groups of colours a theme file nests: `terminal.red` is `colors.terminal.red`.
const GROUPS: &[&str] = &["terminal", "syntax"];

/// Whether a Theme is made for a light or a dark window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    /// Made for a light window.
    Light,
    /// Made for a dark window.
    Dark,
}

impl Appearance {
    fn read(name: &str) -> Option<Self> {
        match name {
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }

    /// The built-in Theme of this appearance: what a Theme of it names only the changes to.
    fn aura(self) -> &'static str {
        match self {
            Self::Light => DEFAULT_LIGHT,
            Self::Dark => DEFAULT_THEME,
        }
    }
}

/// One set of colours, every one of them set: what's left out of a theme file comes from Aura.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Theme {
    /// What the `theme` Setting calls it.
    pub name: String,
    /// Whether it's made for light or for dark: which Aura it's completed from, and where the Settings Card lists it.
    pub appearance: Appearance,
    /// Each colour as `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`, by its name in `COLORS`.
    pub colors: BTreeMap<String, String>,
}

impl Theme {
    /// The colour `key` as red, green, blue and alpha, for the native window.
    pub fn rgba(&self, key: &str) -> Option<[u8; 4]> {
        let digits = self.colors.get(key)?.strip_prefix('#')?;
        let value = |at: usize, wide: usize| {
            let part = digits.get(at..at + wide)?;
            let n = u8::from_str_radix(part, 16).ok()?;
            Some(if wide == 1 { n * SHORTHAND_DIGIT } else { n })
        };
        let wide = if digits.len() > 4 { 2 } else { 1 };
        let alpha = if digits.len() % 4 == 0 { value(3 * wide, wide)? } else { 0xff };
        Some([value(0, wide)?, value(wide, wide)?, value(2 * wide, wide)?, alpha])
    }

    /// The colours as the CSS variables the page and Plugins get (ADR 0009): `cardBorder` is
    /// `--yap-card-border` and `terminal.brightRed` is `--yap-terminal-bright-red`.
    pub fn variables(&self) -> Vec<(String, String)> {
        let name = |key: &str| {
            let mut name = String::from("--yap-");
            for c in key.chars() {
                match c {
                    '.' => name.push('-'),
                    c if c.is_ascii_uppercase() => {
                        name.push('-');
                        name.push(c.to_ascii_lowercase());
                    }
                    c => name.push(c),
                }
            }
            name
        };
        self.colors.iter().map(|(key, value)| (name(key), value.clone())).collect()
    }
}

/// What a Theme in a file says: only the colours it changes.
struct Definition {
    name: String,
    appearance: Appearance,
    colors: BTreeMap<String, String>,
}

/// The Themes that come with yap: Aura Dark, then Aura Light.
pub fn builtin_themes() -> Vec<Theme> {
    built_in().clone()
}

fn built_in() -> &'static Vec<Theme> {
    static THEMES: OnceLock<Vec<Theme>> = OnceLock::new();
    THEMES.get_or_init(|| {
        let (definitions, problems) = parse_themes(BUILT_IN).expect("yap's own theme file is valid JSON");
        assert!(problems.is_empty(), "yap's own theme file has problems: {problems:?}");
        definitions
            .into_iter()
            .map(|d| {
                let theme = Theme { name: d.name, appearance: d.appearance, colors: d.colors };
                assert_eq!(theme.colors.len(), COLORS.len(), "{} sets every colour", theme.name);
                theme
            })
            .collect()
    })
}

/// The built-in Theme of `appearance`, which the Themes in files take their missing colours from.
fn aura(appearance: Appearance) -> &'static Theme {
    let name = appearance.aura();
    built_in().iter().find(|t| t.name == name).expect("yap ships Aura Dark and Aura Light")
}

/// Whether `text` is a colour a Theme can hold: `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`.
fn is_color(text: &str) -> bool {
    let Some(digits) = text.strip_prefix('#') else { return false };
    [3, 4, 6, 8].contains(&digits.len()) && digits.chars().all(|c| c.is_ascii_hexdigit())
}

/// The Themes in `text`, a theme file, and what's wrong with parts of it; or why none can be read.
fn parse_themes(text: &str) -> Result<(Vec<Definition>, Vec<String>), String> {
    let object = jsonc::parse_object(text)?;
    let Some(listed) = object.get("themes").and_then(Value::as_array) else {
        return Err("it needs a \"themes\" list".to_owned());
    };
    let mut problems = Vec::new();
    let mut definitions = Vec::new();
    for (i, entry) in listed.iter().enumerate() {
        let Some(entry) = entry.as_object() else {
            problems.push(format!("theme {} should be an object, not {entry}", i + 1));
            continue;
        };
        let Some(name) = entry.get("name").and_then(Value::as_str).filter(|n| !n.trim().is_empty()) else {
            problems.push(format!("theme {} needs a name", i + 1));
            continue;
        };
        let appearance = entry.get("appearance").and_then(Value::as_str).and_then(Appearance::read);
        let Some(appearance) = appearance else {
            problems.push(format!("\"{name}\": appearance should be \"light\" or \"dark\""));
            continue;
        };
        let colors = read_colors(name, entry.get("colors"), &mut problems);
        definitions.push(Definition { name: name.to_owned(), appearance, colors });
    }
    Ok((definitions, problems))
}

/// The colours a Theme named `name` sets in `colors`, by their names in `COLORS`. A bad one sets
/// nothing, and `problems` says so.
fn read_colors(name: &str, colors: Option<&Value>, problems: &mut Vec<String>) -> BTreeMap<String, String> {
    let mut read = BTreeMap::new();
    let Some(colors) = colors else { return read };
    let Some(colors) = colors.as_object() else {
        problems.push(format!("\"{name}\": colors should be an object, not {colors}"));
        return read;
    };
    let mut set = |key: String, value: &Value| {
        if !COLORS.contains(&key.as_str()) {
            problems.push(format!("\"{name}\": unknown colour {key}"));
        } else if let Some(color) = value.as_str().filter(|v| is_color(v)) {
            read.insert(key, color.to_owned());
        } else {
            problems.push(format!("\"{name}\": {key} should be a colour such as \"#15141b\", not {value}"));
        }
    };
    for (key, value) in colors {
        match value {
            Value::Object(group) if GROUPS.contains(&key.as_str()) => {
                for (member, value) in group {
                    set(format!("{key}.{member}"), value);
                }
            }
            _ => set(key.clone(), value),
        }
    }
    read
}

/// Which of Themes `theme` picks when there's a choice to make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Always the light Theme.
    Light,
    /// Always the dark Theme.
    Dark,
    /// Whichever the system is in, now and as it changes.
    System,
}

/// What the `theme` Setting says: a Theme's name, or a Theme for each mode and which to use.
#[derive(Debug, Clone, PartialEq)]
pub enum ThemeSetting {
    /// One Theme, by its name, whatever the system is in.
    Named(String),
    /// A Theme for light and one for dark, and which of them to wear.
    Modes {
        /// Which of the two to wear.
        mode: Mode,
        /// The name of the light Theme.
        light: String,
        /// The name of the dark Theme.
        dark: String,
    },
}

impl Default for ThemeSetting {
    fn default() -> Self {
        Self::Named(DEFAULT_THEME.to_owned())
    }
}

impl ThemeSetting {
    /// What the value of `theme` sets, or what's wrong with it.
    pub(crate) fn read(value: &Value) -> Result<Self, String> {
        let wrong = || {
            format!(
                "theme should be a Theme's name or {{ \"mode\": \"system\", \"light\": \"Aura Light\", \"dark\": \"Aura Dark\" }}, not {value}"
            )
        };
        let name = |value: Option<&Value>, default: &str| match value {
            None => Some(default.to_owned()),
            Some(Value::String(name)) if !name.trim().is_empty() => Some(name.clone()),
            Some(_) => None,
        };
        match value {
            Value::String(name) if !name.trim().is_empty() => Ok(Self::Named(name.clone())),
            Value::Object(object) => {
                let mode = match object.get("mode").and_then(Value::as_str) {
                    None if !object.contains_key("mode") => Some(Mode::System),
                    Some("light") => Some(Mode::Light),
                    Some("dark") => Some(Mode::Dark),
                    Some("system") => Some(Mode::System),
                    _ => None,
                };
                let light = name(object.get("light"), DEFAULT_LIGHT);
                let dark = name(object.get("dark"), DEFAULT_THEME);
                match (mode, light, dark) {
                    (Some(mode), Some(light), Some(dark)) => Ok(Self::Modes { mode, light, dark }),
                    _ => Err(wrong()),
                }
            }
            _ => Err(wrong()),
        }
    }

    /// Whether the Theme in use changes with the system's appearance.
    pub fn follows_system(&self) -> bool {
        matches!(self, Self::Modes { mode: Mode::System, .. })
    }

    /// The Theme names this says, each with the appearance of the Aura Theme to use when it's unknown.
    fn names(&self) -> Vec<(&str, Appearance)> {
        match self {
            Self::Named(name) => vec![(name, Appearance::Dark)],
            Self::Modes { light, dark, .. } => vec![(light, Appearance::Light), (dark, Appearance::Dark)],
        }
    }
}

/// The Theme the Setting picks while the system is `system`, among `themes`, and what to tell you
/// when it names one there isn't: Aura of the kind it was for stands in.
pub(crate) fn resolve(themes: &[Theme], setting: &ThemeSetting, system: Appearance) -> (Theme, Option<String>) {
    let (name, fallback) = match setting {
        ThemeSetting::Named(name) => (name, Appearance::Dark),
        ThemeSetting::Modes { mode, light, dark } => match mode {
            Mode::Light => (light, Appearance::Light),
            Mode::Dark => (dark, Appearance::Dark),
            Mode::System if system == Appearance::Light => (light, Appearance::Light),
            Mode::System => (dark, Appearance::Dark),
        },
    };
    let find = |name: &str| themes.iter().find(|t| t.name == name);
    let theme = find(name).unwrap_or_else(|| aura(fallback));
    let unknown: Vec<String> = setting
        .names()
        .into_iter()
        .filter(|(name, _)| find(name).is_none())
        .map(|(name, fallback)| format!("\"{name}\" isn't a Theme: yap uses {} instead", fallback.aura()))
        .collect();
    (theme.clone(), (!unknown.is_empty()).then(|| format!("theme {}", unknown.join("; "))))
}

/// The name of the Theme the `theme` Setting `shown` picks while the system is `system`, among
/// `themes`. A value that isn't a good Setting picks the default Theme.
pub(crate) fn in_use(themes: &[Theme], shown: &Value, system: Appearance) -> String {
    let setting = ThemeSetting::read(shown).unwrap_or_default();
    resolve(themes, &setting, system).0.name
}

/// The light Theme the Setting names when it names none for light.
pub(crate) fn default_light() -> &'static str {
    DEFAULT_LIGHT
}

/// The theme files in your `themes/` folder, as last read: the Themes each held when it was good.
#[derive(Default)]
pub(crate) struct UserThemes {
    files: BTreeMap<PathBuf, Loaded>,
}

struct Loaded {
    /// What the file held when it was last read, so an unchanged file isn't read again.
    text: Option<String>,
    /// The Themes of its last good version, each with Aura's colours under it.
    themes: Vec<Theme>,
}

impl UserThemes {
    /// Reads `folder`'s `.json` files again, adding what's wrong with them to `notices`; whether
    /// any changed. A file that can't be read or used keeps its last good version.
    pub(crate) fn reload(&mut self, folder: &Path, notices: &mut Vec<String>) -> bool {
        let mut paths: Vec<PathBuf> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|e| e == "json") && path.is_file())
            .collect();
        paths.sort();
        let mut changed = false;
        let gone: Vec<PathBuf> = self.files.keys().filter(|path| !paths.contains(path)).cloned().collect();
        for path in gone {
            self.files.remove(&path);
            changed = true;
        }
        for path in paths {
            changed |= self.read(&path, notices);
        }
        changed
    }

    fn read(&mut self, path: &Path, notices: &mut Vec<String>) -> bool {
        let shown = path.display();
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) => {
                let unread = self.files.get(path).is_some_and(|loaded| loaded.text.is_none());
                self.files.entry(path.to_path_buf()).or_insert(Loaded { text: None, themes: Vec::new() }).text = None;
                if unread {
                    return false;
                }
                notices.push(format!("can't read {shown}: {e}. yap keeps the Themes it had from it"));
                return true;
            }
        };
        let before = self.files.get(path);
        if before.is_some_and(|loaded| loaded.text.as_deref() == Some(text.as_str())) {
            return false;
        }
        let kept = before.map(|loaded| loaded.themes.clone()).unwrap_or_default();
        let themes = match parse_themes(&text) {
            Ok((definitions, problems)) => {
                notices.extend(problems.into_iter().map(|p| format!("{shown}: {p}")));
                definitions.into_iter().map(complete).collect()
            }
            Err(e) => {
                let keeps = if kept.is_empty() { "yap ignores it" } else { "yap keeps the Themes it had from it" };
                notices.push(format!("can't use {shown}: {e}. {keeps}"));
                kept
            }
        };
        self.files.insert(path.to_path_buf(), Loaded { text: Some(text), themes });
        true
    }

    /// Every Theme there is: the built-in ones, then the ones in your files, in file order. A Theme
    /// of yours wins over an earlier one of the same name, a built-in one included.
    pub(crate) fn all(&self) -> Vec<Theme> {
        let mut themes = built_in().clone();
        for theme in self.files.values().flat_map(|loaded| &loaded.themes) {
            match themes.iter_mut().find(|t| t.name == theme.name) {
                Some(same) => *same = theme.clone(),
                None => themes.push(theme.clone()),
            }
        }
        themes
    }
}

/// `definition` with the colours it leaves out taken from Aura of its appearance.
fn complete(definition: Definition) -> Theme {
    let mut colors = aura(definition.appearance).colors.clone();
    colors.extend(definition.colors);
    Theme { name: definition.name, appearance: definition.appearance, colors }
}

/// Where your theme files are: `themes` next to your settings file.
pub fn themes_folder(settings_file: &Path) -> Option<PathBuf> {
    Some(settings_file.parent()?.join("themes"))
}

/// What the `theme` key `value` sets, saying in `problems` what's wrong with it.
pub(crate) fn read_setting(value: Option<&Value>, problems: &mut Vec<String>) -> Option<ThemeSetting> {
    let value = value?;
    ThemeSetting::read(value).map_err(|problem| problems.push(problem)).ok()
}
