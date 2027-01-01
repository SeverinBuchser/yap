//! The settings a Plugin declares in its `plugin.json` (ADR 0020): what each is called, what values it
//! takes, and what it is while nobody sets it. yap stores, checks and draws them as it does its own.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A setting, as a Plugin declares it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginSetting {
    /// Its name under the Plugin's name in a file: `forges` in `issues.forges`.
    pub key: String,
    /// What values it takes.
    pub kind: SettingType,
    /// What it is while no file sets it.
    pub default: Value,
    /// What the Settings Card calls it.
    pub title: String,
    /// What the Settings Card says it does.
    pub description: String,
    /// Whether only your settings file sets it (`"scope": "you"`), not a Workspace file.
    pub you_only: bool,
}

/// The settings one Plugin declares, in the order it declares them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginSettings {
    /// The Plugin's name, which its settings are stored under.
    pub plugin: String,
    /// What it declares.
    pub settings: Vec<PluginSetting>,
}

/// What values a setting takes, written as `plugin.json` writes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingType {
    Boolean,
    Number,
    String,
    /// One of these strings.
    Enum(Vec<String>),
    /// A map from any string to values of a type, which isn't a map itself.
    Map(Box<SettingType>),
}

impl SettingType {
    /// Whether `value` is of this type.
    pub fn fits(&self, value: &Value) -> bool {
        match self {
            Self::Boolean => value.is_boolean(),
            Self::Number => value.is_number(),
            Self::String => value.is_string(),
            Self::Enum(values) => value.as_str().is_some_and(|value| values.iter().any(|v| v == value)),
            Self::Map(of) => value.as_object().is_some_and(|map| map.values().all(|v| of.fits(v))),
        }
    }

    /// What a value of this type is, as a message says it: "a number".
    pub(crate) fn what(&self) -> String {
        match self {
            Self::Boolean => "true or false".to_owned(),
            Self::Number => "a number".to_owned(),
            Self::String => "a string".to_owned(),
            Self::Enum(values) => {
                let quoted: Vec<String> = values.iter().map(|v| format!("{v:?}")).collect();
                format!("one of {}", quoted.join(", "))
            }
            Self::Map(of) => format!("an object whose values are each {}", of.what()),
        }
    }

    /// Why a Plugin can't declare a setting of this type, if it can't.
    fn check(&self) -> Result<(), Fault> {
        match self {
            Self::Enum(values) if values.is_empty() => Err(Fault::NoValues),
            Self::Map(of) if matches!(**of, Self::Map(_)) => Err(Fault::NestedMap),
            Self::Map(of) => of.check(),
            _ => Ok(()),
        }
    }
}

/// Why the settings of the Plugin `name` are left out: a top-level key of yap's own took its name
/// (ADR 0020).
pub fn why_settings_ignored(name: &str) -> String {
    format!("{name} is a Setting of yap's")
}

/// Why what a `plugin.json` holds as `settings` isn't what a Plugin can declare.
#[derive(Debug, thiserror::Error)]
pub(super) enum DeclarationError {
    /// A key that couldn't stand after the Plugin's name in a file.
    #[error("a setting's key {0:?} should be letters, digits, - and _")]
    Key(String),
    /// The setting of this key is declared wrongly.
    #[error("the setting {key}: {fault}")]
    Setting { key: String, fault: Fault },
}

/// What's wrong with one setting's declaration.
#[derive(Debug, thiserror::Error)]
pub(super) enum Fault {
    /// It has a field too many or too few, or a type there isn't.
    #[error(transparent)]
    Shape(#[from] serde_json::Error),
    /// Its type is an enum of nothing.
    #[error("an enum lists no values")]
    NoValues,
    /// Its type is a map of maps.
    #[error("a map can't hold maps")]
    NestedMap,
    /// Its default isn't of its type, which is what this says a value is.
    #[error("its default should be {0}")]
    Default(String),
}

/// Where a setting can be set, when not everywhere.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Scope {
    You,
}

/// A setting as `plugin.json` holds it, under its key.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Declared {
    #[serde(rename = "type")]
    kind: SettingType,
    default: Value,
    title: String,
    description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scope: Option<Scope>,
}

/// The settings `declared` holds, the `settings` of a `plugin.json`, or why they aren't what a Plugin
/// can declare.
pub(super) fn parse(declared: &Map<String, Value>) -> Result<Vec<PluginSetting>, DeclarationError> {
    declared
        .iter()
        .map(|(key, value)| {
            // A key with a `.` couldn't be told from the Plugin's name in `issues.forges`.
            if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return Err(DeclarationError::Key(key.clone()));
            }
            let error = |fault| DeclarationError::Setting { key: key.clone(), fault };
            let declared = Declared::deserialize(value).map_err(|e| error(e.into()))?;
            declared.kind.check().map_err(error)?;
            if !declared.kind.fits(&declared.default) {
                return Err(error(Fault::Default(declared.kind.what())));
            }
            Ok(PluginSetting {
                key: key.clone(),
                kind: declared.kind,
                default: declared.default,
                title: declared.title,
                description: declared.description,
                you_only: declared.scope.is_some(),
            })
        })
        .collect()
}

/// `settings` as `plugin.json` holds them, for the one an install writes.
pub(super) fn manifest(settings: &[PluginSetting]) -> Value {
    let declared = |setting: &PluginSetting| Declared {
        kind: setting.kind.clone(),
        default: setting.default.clone(),
        title: setting.title.clone(),
        description: setting.description.clone(),
        scope: setting.you_only.then_some(Scope::You),
    };
    let entry = |s: &PluginSetting| (s.key.clone(), serde_json::to_value(declared(s)).unwrap_or_default());
    Value::Object(settings.iter().map(entry).collect())
}
