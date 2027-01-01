//! The Plugins yap can open: the Built-in Plugins it ships, and those installed in yap's own folder.
//! Install (or update), uninstall, list and load.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Map, Value};

use super::{Action, INTERFACE, Plugin, PluginError, Plugins, action, setting};
use crate::settings::FILE_KEYS;

/// The files a Plugin is made of; the page is built from the last two. A Plugin without a Backend
/// is these three files, and nothing else of its folder is installed. One with a Backend is the
/// whole folder, as its Backend may need any of it.
pub(super) const MANIFEST: &str = "plugin.json";
pub(super) const INDEX: &str = "index.html";
pub(super) const SCRIPT: &str = "plugin.js";

/// A folder never installed with a Plugin's Backend: it is the Plugin's history, not the Plugin.
const SKIPPED: &str = ".git";

/// The longest a Plugin's name is: it's a folder's name.
const MAX_NAME: usize = 64;

#[derive(Deserialize)]
struct Manifest {
    name: String,
    /// The version of the interface it's written for.
    interface: u32,
    /// The program its Backend runs, and its arguments (ADR 0013).
    #[serde(default)]
    backend: Option<Vec<String>>,
    /// Whether its Card has yap's prompt bar under it (ADR 0016).
    #[serde(default, rename = "promptBar")]
    prompt_bar: bool,
    /// The buttons it adds to other kinds of Card (ADR 0017).
    #[serde(default)]
    actions: Vec<Action>,
    /// The settings it declares (ADR 0020).
    #[serde(default)]
    settings: Map<String, Value>,
}

/// What `install` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub name: String,
    /// Whether it replaced an installed Plugin of that name.
    pub updated: bool,
}

/// A Plugin, as `yap plugin list` shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    /// Why it can't be opened, if it can't: written for another interface, or damaged.
    pub problem: Option<String>,
    /// Whether it ships with yap.
    pub builtin: bool,
    /// The command its Backend runs, words joined by spaces, when it has one.
    pub backend: Option<String>,
    /// The buttons it adds to other kinds of Card (ADR 0017).
    pub actions: Vec<Action>,
    /// Whether it declares settings that yap ignores, as a top-level key of yap's own has its name
    /// (ADR 0020).
    pub settings_ignored: bool,
}

/// Whether `name` is one a Plugin can have: lower-case letters, digits, `-` and `_`, starting with a
/// letter or digit. Nothing else may reach the folder's path.
pub(super) fn check_name(name: &str) -> Result<(), PluginError> {
    let ok = !name.is_empty()
        && name.len() <= MAX_NAME
        && name.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        // `yap plugin send 42` names Card 42.
        && !name.chars().all(|c| c.is_ascii_digit());
    if ok { Ok(()) } else { Err(PluginError::BadName(name.to_owned())) }
}

fn read(path: &Path) -> Result<String, PluginError> {
    std::fs::read_to_string(path).map_err(|source| PluginError::Read { path: path.to_path_buf(), source })
}

/// The Plugin made of `manifest` (read from `manifest_path`), `index_html` and `plugin_js`, checked:
/// a valid `plugin.json` for an interface this yap offers.
pub(super) fn parse_plugin(
    manifest_path: &Path,
    manifest: &str,
    index_html: String,
    plugin_js: String,
) -> Result<Plugin, PluginError> {
    let manifest: Manifest = serde_json::from_str(manifest)
        .map_err(|e| PluginError::Manifest { path: manifest_path.to_path_buf(), message: e.to_string() })?;
    check_name(&manifest.name)?;
    if manifest.interface != INTERFACE {
        return Err(PluginError::Unsupported { name: manifest.name, found: manifest.interface });
    }
    if manifest.backend.as_ref().is_some_and(|b| b.first().is_none_or(String::is_empty)) {
        return Err(PluginError::Manifest {
            path: manifest_path.to_path_buf(),
            message: "its `backend` names no program".to_owned(),
        });
    }
    action::check(&manifest.actions)
        .map_err(|message| PluginError::Manifest { path: manifest_path.to_path_buf(), message })?;
    let settings = setting::parse(&manifest.settings)
        .map_err(|e| PluginError::Manifest { path: manifest_path.to_path_buf(), message: e.to_string() })?;
    Ok(Plugin::new(manifest.name, index_html, plugin_js, manifest.backend)
        .with_settings(settings)
        .with_prompt_bar(manifest.prompt_bar)
        .with_actions(manifest.actions))
}

/// The Plugin in `folder`, checked: a valid `plugin.json` for an interface this yap offers, and the
/// files the page is made of. Its Backend runs in `folder`.
pub(super) fn read_plugin(folder: &Path) -> Result<Plugin, PluginError> {
    let manifest_path = folder.join(MANIFEST);
    let plugin =
        parse_plugin(&manifest_path, &read(&manifest_path)?, read(&folder.join(INDEX))?, read(&folder.join(SCRIPT))?)?;
    Ok(plugin.in_folder(folder.to_path_buf()))
}

fn write_error(path: &Path) -> impl FnOnce(std::io::Error) -> PluginError {
    let path = path.to_path_buf();
    move |source| PluginError::Write { path, source }
}

fn write(path: &Path, contents: &str) -> Result<(), PluginError> {
    std::fs::write(path, contents).map_err(write_error(path))
}

/// Copies the folder `from` into `to`, files keeping their permissions, leaving out `SKIPPED` and
/// links to folders.
fn copy_folder(from: &Path, to: &Path) -> Result<(), PluginError> {
    std::fs::create_dir_all(to).map_err(write_error(to))?;
    let entries = std::fs::read_dir(from).map_err(|source| PluginError::Read { path: from.to_path_buf(), source })?;
    for entry in entries {
        let entry = entry.map_err(|source| PluginError::Read { path: from.to_path_buf(), source })?;
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        if entry.file_name() == SKIPPED {
            continue;
        }
        if source.is_dir() {
            // A link to a folder could lead anywhere, even back up into this one.
            if !entry.file_type().is_ok_and(|t| t.is_symlink()) {
                copy_folder(&source, &target)?;
            }
        } else {
            std::fs::copy(&source, &target).map_err(write_error(&target))?;
        }
    }
    Ok(())
}

impl Plugins {
    fn folder_of(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }

    /// Copies the Plugin in `from` into yap's own folder, or updates the installed one of that name.
    /// Before installing a Backend, it calls `confirm` with its command, unless the Plugin is
    /// installed with that command already: a Backend runs with your rights (ADR 0013). Refuses a
    /// Plugin written for an interface this yap doesn't offer, or one named as a Built-in Plugin,
    /// leaving what's installed.
    pub fn install(&self, from: &Path, confirm: impl FnOnce(&[String]) -> bool) -> Result<Installed, PluginError> {
        let plugin = read_plugin(from)?;
        if self.builtins.has(&plugin.name) {
            return Err(PluginError::BuiltIn(plugin.name));
        }
        if FILE_KEYS.contains(&plugin.name.as_str()) {
            return Err(PluginError::SettingKey(plugin.name));
        }
        let target = self.folder_of(&plugin.name);
        if let Some(backend) = plugin.backend() {
            let before = read_plugin(&target).ok();
            let known = before.as_ref().and_then(Plugin::backend) == Some(backend);
            if !known && !confirm(backend) {
                return Err(PluginError::Declined(plugin.name));
            }
        }
        std::fs::create_dir_all(&self.folder).map_err(write_error(&self.folder))?;
        // Written beside the target and moved in, so an update that fails halfway leaves the old one.
        let staging = tempfile::Builder::new()
            .prefix(".installing-")
            .tempdir_in(&self.folder)
            .map_err(write_error(&self.folder))?;
        if plugin.backend().is_some() {
            copy_folder(from, staging.path())?;
        }
        let mut manifest = serde_json::json!({ "name": plugin.name, "interface": INTERFACE });
        if let Some(backend) = plugin.backend() {
            manifest["backend"] = backend.into();
        }
        if plugin.has_prompt_bar() {
            manifest["promptBar"] = true.into();
        }
        if !plugin.actions().is_empty() {
            manifest["actions"] = serde_json::to_value(plugin.actions()).unwrap_or_default();
        }
        if !plugin.settings().is_empty() {
            manifest["settings"] = setting::manifest(plugin.settings());
        }
        write(&staging.path().join(MANIFEST), &manifest.to_string())?;
        write(&staging.path().join(INDEX), plugin.index_html())?;
        write(&staging.path().join(SCRIPT), plugin.plugin_js())?;
        let updated = target.exists();
        if updated {
            std::fs::remove_dir_all(&target).map_err(write_error(&target))?;
        }
        let staged = staging.keep();
        std::fs::rename(&staged, &target).map_err(write_error(&target))?;
        Ok(Installed { name: plugin.name, updated })
    }

    /// Removes the installed Plugin `name`. A Built-in Plugin can't be removed.
    pub fn uninstall(&self, name: &str) -> Result<(), PluginError> {
        check_name(name)?;
        if self.builtins.has(name) {
            return Err(PluginError::BuiltIn(name.to_owned()));
        }
        let folder = self.folder_of(name);
        if !folder.is_dir() {
            return Err(PluginError::NotInstalled(name.to_owned()));
        }
        std::fs::remove_dir_all(&folder).map_err(write_error(&folder))
    }

    /// The Plugins yap can open, Built-in Plugins and installed ones, by name. One that can't be
    /// opened is listed with what's wrong.
    pub fn list(&self) -> Vec<Listed> {
        let installed = std::fs::read_dir(&self.folder).into_iter().flatten().filter_map(Result::ok);
        let installed = installed
            .filter(|e| e.path().is_dir())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|name| !name.starts_with('.') && !self.builtins.has(name));
        let mut listed: Vec<Listed> = self
            .builtins
            .names()
            .into_iter()
            .chain(installed)
            .map(|name| {
                let loaded = self.load(&name);
                Listed {
                    builtin: self.builtins.has(&name),
                    backend: loaded.as_ref().ok().and_then(Plugin::backend).map(|b| b.join(" ")),
                    actions: loaded.as_ref().map(|p| p.actions().to_vec()).unwrap_or_default(),
                    settings_ignored: FILE_KEYS.contains(&name.as_str())
                        && loaded.as_ref().is_ok_and(|p| !p.settings().is_empty()),
                    problem: loaded.err().map(|e| e.to_string()),
                    name,
                }
            })
            .collect();
        listed.sort_by(|a, b| a.name.cmp(&b.name));
        listed
    }

    /// The Plugin `name`, to open: a Built-in Plugin, else the installed one, whose interface is
    /// checked again, as yap may have changed.
    pub fn load(&self, name: &str) -> Result<Plugin, PluginError> {
        check_name(name)?;
        if let Some(plugin) = self.builtins.load(name) {
            return plugin;
        }
        let folder = self.folder_of(name);
        if !folder.is_dir() {
            return Err(PluginError::NotInstalled(name.to_owned()));
        }
        let plugin = read_plugin(&folder)?;
        // The folder's name is the Plugin's: a renamed folder isn't that Plugin.
        if plugin.name != name {
            return Err(PluginError::Manifest {
                path: folder.join(MANIFEST),
                message: format!("it names the Plugin {}, but the folder is {name}", plugin.name),
            });
        }
        Ok(plugin)
    }
}
