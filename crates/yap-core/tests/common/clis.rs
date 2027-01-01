//! The fake `gh` and `glab` of `tests/fixtures/issues`, for the tests of the issues Plugin's Forges.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use yap_core::{Forge, ForgeStatus, cli_forges};

use super::Folder;

/// The fake CLIs, or one of them, in a folder of their own with what they answer.
pub(crate) struct Clis(Folder);

impl Clis {
    pub(crate) fn with(names: &[&str]) -> Self {
        let folder = Folder::new();
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/issues");
        for name in names {
            std::fs::copy(fixtures.join(name), folder.path().join(name)).unwrap();
        }
        Self(folder)
    }

    pub(crate) fn both() -> Self {
        Self::with(&["gh", "glab"])
    }

    pub(crate) fn answer(&self, file: &str, content: &str) {
        self.0.write(file, content);
    }

    /// A folder without either CLI, with these package managers.
    pub(crate) fn managers(names: &[&str]) -> Self {
        let clis = Self::with(&[]);
        for name in names {
            clis.program(name);
        }
        clis
    }

    /// Puts a program of `name` beside them, which does nothing.
    pub(crate) fn program(&self, name: &str) {
        self.answer(name, "#!/bin/sh\n");
        let runnable = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(self.0.path().join(name), runnable).unwrap();
    }

    /// Their folder.
    pub(crate) fn path(&self) -> &Path {
        self.0.path()
    }

    /// The adapter known by `key`.
    pub(crate) fn forge(&self, key: &str) -> Box<dyn Forge> {
        cli_forges(Some(self.0.path().as_os_str())).into_iter().find(|f| f.key() == key).unwrap()
    }

    pub(crate) fn status(&self, key: &str, host: &str) -> ForgeStatus {
        self.forge(key).status(host).unwrap()
    }

    /// The calls the CLIs had, one line each.
    pub(crate) fn calls(&self) -> Vec<String> {
        let calls = std::fs::read_to_string(self.0.path().join("calls")).unwrap_or_default();
        calls.lines().map(str::to_owned).collect()
    }
}
