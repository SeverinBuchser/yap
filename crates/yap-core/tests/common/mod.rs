//! Helpers the seam A tests share: fresh folders and git repositories in the temp folder, and
//! Sessions with what they reported.

// Each test file uses only some of them.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

pub(crate) mod clis;
pub(crate) mod releases;
pub(crate) mod session;

/// A fresh folder in the temp folder, removed when dropped.
pub(crate) struct Folder(PathBuf);

impl Folder {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("yap-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path.canonicalize().unwrap())
    }

    /// A folder that's a git repository with `files` committed.
    pub(crate) fn repo(files: &[(&str, &str)]) -> Self {
        let folder = Self::new();
        folder.git(&["init", "-q"]);
        for (path, content) in files {
            folder.write(path, content);
        }
        folder.commit("first");
        folder
    }

    /// Commits everything in the folder with `message` (which may span lines).
    pub(crate) fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&[
            "-c",
            "user.name=yap",
            "-c",
            "user.email=yap@example.com",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            message,
        ]);
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }

    pub(crate) fn write(&self, path: &str, content: &str) {
        let full = self.0.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, content).unwrap();
    }

    pub(crate) fn git(&self, args: &[&str]) {
        let status = Command::new("git").arg("-C").arg(&self.0).args(args).status().unwrap();
        assert!(status.success(), "git {args:?} failed");
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
