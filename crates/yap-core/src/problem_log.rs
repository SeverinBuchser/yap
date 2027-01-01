//! The log of what went wrong in a window's page (#46): an app started from the Dock or a launcher
//! has no console to read, so what only the page can see goes to a file in yap's own folder.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The log's name in yap's own folder.
const FILE: &str = "problems.log";

/// The size in bytes past which the log starts again: room for hundreds of problems, and no more, as
/// nothing else ever clears it.
const MAX_SIZE: u64 = 256 * 1024;

/// The longest one problem may be, in characters, so the page can't fill the disk with one.
const MAX_PROBLEM: usize = 2000;

/// The log of problems, shared by every window.
#[derive(Debug)]
pub struct ProblemLog {
    file: PathBuf,
    /// Held while writing, so two windows' lines don't mix.
    writing: Mutex<()>,
}

impl ProblemLog {
    /// The log in `data`, yap's own folder. It's made with the first problem.
    pub fn in_data_folder(data: &Path) -> Self {
        Self { file: data.join(FILE), writing: Mutex::new(()) }
    }

    /// Adds `problem` as one line, after yap's version: control characters become spaces, and what's
    /// past `MAX_PROBLEM` is cut. A log past `MAX_SIZE` is emptied first.
    pub fn note(&self, problem: &str) -> std::io::Result<()> {
        let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(folder) = self.file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let full = std::fs::metadata(&self.file).is_ok_and(|m| m.len() > MAX_SIZE);
        let line: String = problem.chars().take(MAX_PROBLEM).map(|c| if c.is_control() { ' ' } else { c }).collect();
        let mut options = std::fs::OpenOptions::new();
        options.create(true).write(true);
        if full {
            options.truncate(true)
        } else {
            options.append(true)
        };
        options.open(&self.file)?.write_all(format!("yap {}: {line}\n", crate::VERSION).as_bytes())
    }
}
