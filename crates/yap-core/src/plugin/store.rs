//! The Plugins installed in yap's own folder: install (or update), uninstall, list and load.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::{INTERFACE, Plugin, PluginError, Plugins};

/// The files a Plugin is made of; the page is built from the last two, and nothing else of a
/// Plugin's folder is used or installed.
const MANIFEST: &str = "plugin.json";
const INDEX: &str = "index.html";
const SCRIPT: &str = "plugin.js";

/// The longest a Plugin's name is: it's a folder's name.
const MAX_NAME: usize = 64;

#[derive(Deserialize)]
struct Manifest {
    name: String,
    /// The version of the interface it's written for.
    interface: u32,
}

/// What `install` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub name: String,
    /// Whether it replaced an installed Plugin of that name.
    pub updated: bool,
}

/// A Plugin in yap's folder, as `yap plugin list` shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    /// Why it can't be opened, if it can't: written for another interface, or damaged.
    pub problem: Option<String>,
}

/// Whether `name` is one a Plugin can have: lower-case letters, digits, `-` and `_`, starting with a
/// letter or digit. Nothing else may reach the folder's path.
fn check_name(name: &str) -> Result<(), PluginError> {
    let ok = !name.is_empty()
        && name.len() <= MAX_NAME
        && name.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if ok { Ok(()) } else { Err(PluginError::BadName(name.to_owned())) }
}

fn read(path: &Path) -> Result<String, PluginError> {
    std::fs::read_to_string(path).map_err(|source| PluginError::Read { path: path.to_path_buf(), source })
}

/// The Plugin in `folder`, checked: a valid `plugin.json` for an interface this yap offers, and the
/// files the page is made of.
fn read_plugin(folder: &Path) -> Result<Plugin, PluginError> {
    let manifest_path = folder.join(MANIFEST);
    let manifest: Manifest = serde_json::from_str(&read(&manifest_path)?)
        .map_err(|e| PluginError::Manifest { path: manifest_path.clone(), message: e.to_string() })?;
    check_name(&manifest.name)?;
    if manifest.interface != INTERFACE {
        return Err(PluginError::Unsupported { name: manifest.name, found: manifest.interface });
    }
    Ok(Plugin::new(manifest.name, read(&folder.join(INDEX))?, read(&folder.join(SCRIPT))?))
}

fn write(path: &Path, contents: &str) -> Result<(), PluginError> {
    std::fs::write(path, contents).map_err(|source| PluginError::Write { path: path.to_path_buf(), source })
}

impl Plugins {
    fn folder_of(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }

    /// Copies the Plugin in `from` into yap's own folder, or updates the installed one of that name.
    /// Refuses a Plugin written for an interface this yap doesn't offer, leaving what's installed.
    pub fn install(&self, from: &Path) -> Result<Installed, PluginError> {
        let plugin = read_plugin(from)?;
        let target = self.folder_of(&plugin.name);
        std::fs::create_dir_all(&self.folder)
            .map_err(|source| PluginError::Write { path: self.folder.clone(), source })?;
        // Written beside the target and moved in, so an update that fails halfway leaves the old one.
        let staging = tempfile::Builder::new()
            .prefix(".installing-")
            .tempdir_in(&self.folder)
            .map_err(|source| PluginError::Write { path: self.folder.clone(), source })?;
        let manifest = serde_json::json!({ "name": plugin.name, "interface": INTERFACE });
        write(&staging.path().join(MANIFEST), &manifest.to_string())?;
        write(&staging.path().join(INDEX), plugin.index_html())?;
        write(&staging.path().join(SCRIPT), plugin.plugin_js())?;
        let updated = target.exists();
        if updated {
            std::fs::remove_dir_all(&target).map_err(|source| PluginError::Write { path: target.clone(), source })?;
        }
        let staged = staging.keep();
        std::fs::rename(&staged, &target).map_err(|source| PluginError::Write { path: target.clone(), source })?;
        Ok(Installed { name: plugin.name, updated })
    }

    /// Removes the installed Plugin `name`.
    pub fn uninstall(&self, name: &str) -> Result<(), PluginError> {
        check_name(name)?;
        let folder = self.folder_of(name);
        if !folder.is_dir() {
            return Err(PluginError::NotInstalled(name.to_owned()));
        }
        std::fs::remove_dir_all(&folder).map_err(|source| PluginError::Write { path: folder, source })
    }

    /// The installed Plugins, by name. A folder that can't be opened is listed with what's wrong.
    pub fn list(&self) -> Vec<Listed> {
        let Ok(entries) = std::fs::read_dir(&self.folder) else { return Vec::new() };
        let mut listed: Vec<Listed> = entries
            .filter_map(Result::ok)
            .filter(|e| e.path().is_dir())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|name| !name.starts_with('.'))
            .map(|name| {
                let problem = self.load(&name).err().map(|e| e.to_string());
                Listed { name, problem }
            })
            .collect();
        listed.sort_by(|a, b| a.name.cmp(&b.name));
        listed
    }

    /// The installed Plugin `name`, to open: its interface is checked again, as yap may have changed.
    pub fn load(&self, name: &str) -> Result<Plugin, PluginError> {
        check_name(name)?;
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
