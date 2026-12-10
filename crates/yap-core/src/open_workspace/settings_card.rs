//! The Settings Card's side of an open Workspace (#23): what your settings file and the Workspace
//! file say, and writing a change into one of them, which then applies at once.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{Map, Value};

use super::OpenWorkspace;
use crate::settings_edit::{self as edit, ScopeView, SettingsError, SettingsScope, SettingsView, default_value, same};
use crate::workspace_file::edit_settings;
use crate::{jsonc, theme};

/// Held from reading a file to writing it back, so two windows changing the Settings (or adding a
/// Folder) at once each keep their change. One lock for every file: a change is brief, and yap has few files to write.
pub(super) static WRITING: Mutex<()> = Mutex::new(());

impl OpenWorkspace {
    /// What the Settings Card shows: each Setting, what your settings file and the Workspace file (if
    /// there is one) say of it, and every Theme. Read from the files now.
    pub fn settings_view(&self) -> SettingsView {
        let mut you = self.scope_view(SettingsScope::You, default_value);
        let workspace = self.file().is_some().then(|| {
            let below = |key: &str| you.values.iter().find(|s| s.key == key).map_or(Value::Null, |s| s.shown.clone());
            self.scope_view(SettingsScope::Workspace, below)
        });
        // A bad value in the Workspace file overrides nothing.
        for state in &mut you.values {
            let set = workspace.as_ref().and_then(|w| w.values.iter().find(|s| s.key == state.key));
            state.overridden = set.is_some_and(|s| s.value.is_some() && s.problem.is_none());
        }
        let (_, themes, system) = self.theme_inputs();
        let in_use = |scope: &ScopeView| {
            let shown = scope.values.iter().find(|s| s.key == "theme").map_or(Value::Null, |s| s.shown.clone());
            theme::in_use(&themes, &shown, system)
        };
        you.theme_in_use = in_use(&you);
        let workspace = workspace.map(|mut scope| {
            scope.theme_in_use = in_use(&scope);
            scope
        });
        SettingsView {
            settings: edit::infos(),
            you,
            workspace,
            themes,
            default_light: theme::default_light().to_owned(),
            default_dark: theme::DEFAULT_THEME.to_owned(),
        }
    }

    /// Sets the Setting `key` in the file of `scope` to `value`, or, with `None`, removes it. The
    /// file is rewritten as JSON, keeping the order of its keys, and what it says applies at once.
    /// Under You a value that is the default removes the key; in a Workspace file it stays, since
    /// it overrides what you set.
    pub fn change_setting(&self, scope: SettingsScope, key: &str, value: Option<Value>) -> Result<(), SettingsError> {
        if !edit::KEYS.contains(&key) {
            return Err(SettingsError::Unknown(key.to_owned()));
        }
        if scope == SettingsScope::Workspace && edit::YOU_ONLY == key {
            return Err(SettingsError::YouOnly(key.to_owned()));
        }
        let value = value.map(|value| edit::normal(&value));
        if let Some(value) = &value {
            edit::check(key, value).map_err(SettingsError::Rejected)?;
        }
        let default = scope == SettingsScope::You && value.as_ref().is_some_and(|v| same(v, &default_value(key)));
        let value = value.filter(|_| !default);
        self.write(scope, |map, prefix| edit::set_in(map, prefix, key, value))
    }

    /// Removes every Setting from the file of `scope`: your settings file is left as `{}`; a Workspace
    /// file keeps what isn't a Setting, its Folders and environment.
    pub fn reset_settings(&self, scope: SettingsScope) -> Result<(), SettingsError> {
        match scope {
            SettingsScope::You => self.write(scope, |map, _| map.clear()),
            SettingsScope::Workspace => self.write(scope, edit::clear_workspace),
        }
    }

    /// The file of `scope`: your settings file, or the window's Workspace file.
    pub fn scope_file(&self, scope: SettingsScope) -> Result<PathBuf, SettingsError> {
        match scope {
            SettingsScope::You => self.settings_file.clone().ok_or(SettingsError::NoSettingsFile),
            SettingsScope::Workspace => self.file().ok_or(SettingsError::NoWorkspaceFile),
        }
    }

    /// The JSON the file of `scope` holds now: `{}` for a settings file that isn't there yet.
    fn load(&self, scope: SettingsScope, file: &Path) -> Result<Map<String, Value>, SettingsError> {
        let io = |e: std::io::Error| SettingsError::Io { file: file.to_path_buf(), message: e.to_string() };
        let text = match std::fs::read_to_string(file) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && scope == SettingsScope::You => "{}".to_owned(),
            Err(e) => return Err(io(e)),
        };
        jsonc::parse_object(&text).map_err(|message| SettingsError::NotJson { file: file.to_path_buf(), message })
    }

    /// The Settings of `scope` as the Card shows them.
    fn scope_view(&self, scope: SettingsScope, below: impl Fn(&str) -> Value) -> ScopeView {
        let you = scope == SettingsScope::You;
        let file = match self.scope_file(scope) {
            Ok(file) => file,
            Err(e) => return edit::unreadable(None, e.to_string(), you, below),
        };
        let shown = Some(file.to_string_lossy().into_owned());
        let mut object = match self.load(scope, &file) {
            Ok(object) => object,
            Err(SettingsError::NotJson { message, .. } | SettingsError::Io { message, .. }) => {
                return edit::unreadable(shown, message, you, below);
            }
            Err(e) => return edit::unreadable(shown, e.to_string(), you, below),
        };
        let mut raw = Map::new();
        let read = match scope {
            SettingsScope::You => {
                raw = object;
                Ok(())
            }
            SettingsScope::Workspace => {
                edit_settings(&file, &mut object, |map, prefix| raw = edit::unprefixed(map, prefix))
            }
        };
        if let Err(message) = read {
            return edit::unreadable(shown, message, you, below);
        }
        ScopeView { file: shown, error: None, values: edit::states(&raw, you, below), theme_in_use: String::new() }
    }

    /// Lets `change` edit the JSON of the file of `scope`, given what each key starts with there, and
    /// writes it, if that changed anything, as JSON with its keys in the order they were. Then reads it.
    fn write(
        &self,
        scope: SettingsScope,
        change: impl FnOnce(&mut Map<String, Value>, &str),
    ) -> Result<(), SettingsError> {
        let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let file = self.scope_file(scope)?;
        let mut object = self.load(scope, &file)?;
        let before = object.clone();
        match scope {
            SettingsScope::You => change(&mut object, ""),
            SettingsScope::Workspace => edit_settings(&file, &mut object, change)
                .map_err(|message| SettingsError::NotJson { file: file.clone(), message })?,
        }
        // Comments are only dropped when there's something to change.
        if object == before {
            return Ok(());
        }
        let io = |e: std::io::Error| SettingsError::Io { file: file.clone(), message: e.to_string() };
        let mut text = serde_json::to_string_pretty(&object)
            .map_err(|e| SettingsError::Io { file: file.clone(), message: e.to_string() })?;
        text.push('\n');
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder).map_err(io)?;
        }
        std::fs::write(&file, text).map_err(io)?;
        self.reload();
        Ok(())
    }
}
