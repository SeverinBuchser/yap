//! The Built-in Plugins (ADR 0014): Plugins that ship inside yap, written to the same interface as
//! any other, from `plugins/` at the repository's root. A release carries them in its binary; a dev
//! build reads them from that folder, so a page can be worked on without building again.

use std::path::{Path, PathBuf};

use super::store::{MANIFEST, check_name, parse_plugin, read_plugin};
use super::{Plugin, PluginError};

/// A Built-in Plugin the binary carries: its three files.
struct Embedded {
    name: &'static str,
    manifest: &'static str,
    index_html: &'static str,
    plugin_js: &'static str,
}

/// The Built-in Plugins this binary carries, as `build.rs` found them.
static EMBEDDED: &[Embedded] = include!(concat!(env!("OUT_DIR"), "/builtin_plugins.rs"));

/// Where the Built-in Plugins come from.
#[derive(Debug, Clone, Default)]
pub enum Builtins {
    /// None: only installed Plugins.
    #[default]
    None,
    /// The ones this binary carries.
    Embedded,
    /// Each folder of this one that holds a `plugin.json`: `plugins/` in a dev build.
    Folder(PathBuf),
}

impl Builtins {
    /// The Built-in Plugins of a release, or for a dev build (`dev`) the ones in the repository's
    /// `plugins/`, which yap's sources are in.
    pub fn for_build(dev: bool) -> Self {
        if dev { Self::Folder(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins")) } else { Self::Embedded }
    }

    /// Their names.
    pub(super) fn names(&self) -> Vec<String> {
        match self {
            Self::None => Vec::new(),
            Self::Embedded => EMBEDDED.iter().map(|e| e.name.to_owned()).collect(),
            Self::Folder(folder) => std::fs::read_dir(folder)
                .into_iter()
                .flatten()
                .filter_map(Result::ok)
                .filter(|e| e.path().join(MANIFEST).is_file())
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|name| check_name(name).is_ok())
                .collect(),
        }
    }

    /// Whether `name` is a Built-in Plugin's.
    pub(super) fn has(&self, name: &str) -> bool {
        self.names().iter().any(|n| n == name)
    }

    /// The Built-in Plugin `name`, or `None` when there's none of that name.
    pub(super) fn load(&self, name: &str) -> Option<Result<Plugin, PluginError>> {
        let plugin = match self {
            Self::None => return None,
            Self::Embedded => {
                let e = EMBEDDED.iter().find(|e| e.name == name)?;
                let path = Path::new("plugins").join(e.name).join(MANIFEST);
                parse_plugin(&path, e.manifest, e.index_html.to_owned(), e.plugin_js.to_owned())
            }
            Self::Folder(folder) => {
                let folder = folder.join(name);
                if !folder.join(MANIFEST).is_file() || check_name(name).is_err() {
                    return None;
                }
                read_plugin(&folder)
            }
        };
        Some(plugin.and_then(|p| match p.name == name {
            true => Ok(p.built_in()),
            false => Err(PluginError::Manifest {
                path: PathBuf::from(name).join(MANIFEST),
                message: format!("it names the Plugin {}, but the Built-in Plugin is {name}", p.name),
            }),
        }))
    }
}
