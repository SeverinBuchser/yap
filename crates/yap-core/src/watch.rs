//! Watching the files open in Viewers, so they reload when a Program (Claude Code, say) changes
//! them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};

/// Why a file can't be watched.
#[derive(Debug, thiserror::Error)]
pub enum WatchError {
    /// The OS gave no way to watch files.
    #[error("can't watch files: {0}")]
    Start(String),
    /// The file's folder can't be watched, usually because it's gone.
    #[error("can't watch {path}: {message}")]
    Watch { path: PathBuf, message: String },
}

/// Reports changes to the files it watches. It watches each file's folder rather than the file,
/// because editors and Claude Code save by writing a new file and renaming it over the old one,
/// which a watch on the old file would miss.
pub struct FileWatch {
    watcher: Mutex<RecommendedWatcher>,
    /// How many times each file is watched, shared with the thread that reports changes.
    files: Arc<Mutex<HashMap<PathBuf, usize>>>,
    /// How many watched files each watched folder holds.
    folders: Mutex<HashMap<PathBuf, usize>>,
}

impl FileWatch {
    /// A FileWatch that calls `on_change` with the path of a watched file each time it's written,
    /// created, replaced or deleted. One save can call it more than once. It runs on a thread of
    /// its own.
    pub fn new(on_change: impl Fn(&Path) + Send + 'static) -> Result<Self, WatchError> {
        let files: Arc<Mutex<HashMap<PathBuf, usize>>> = Arc::default();
        let watched = Arc::clone(&files);
        let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            // Best effort: an error here is the OS dropping events, and the next save reports again.
            let Ok(event) = event else { return };
            if matches!(event.kind, EventKind::Access(_)) {
                return;
            }
            let changed: Vec<PathBuf> = {
                let files = watched.lock().unwrap_or_else(|e| e.into_inner());
                event.paths.into_iter().filter(|path| files.contains_key(path)).collect()
            };
            for path in changed {
                on_change(&path);
            }
        })
        .map_err(|e| WatchError::Start(e.to_string()))?;
        Ok(Self { watcher: Mutex::new(watcher), files, folders: Mutex::default() })
    }

    /// Starts reporting changes to `file`, given with every link resolved, as the OS reports paths.
    /// Watching a file twice needs two `unwatch` calls to stop.
    pub fn watch(&self, file: &Path) -> Result<(), WatchError> {
        let folder = folder_of(file);
        let mut folders = self.folders.lock().unwrap_or_else(|e| e.into_inner());
        if !folders.contains_key(&folder) {
            let mut watcher = self.watcher.lock().unwrap_or_else(|e| e.into_inner());
            watcher
                .watch(&folder, RecursiveMode::NonRecursive)
                .map_err(|e| WatchError::Watch { path: file.to_path_buf(), message: e.to_string() })?;
        }
        *folders.entry(folder).or_default() += 1;
        *self.files.lock().unwrap_or_else(|e| e.into_inner()).entry(file.to_path_buf()).or_default() += 1;
        Ok(())
    }

    /// Stops one `watch` of `file`. Unwatching a file that isn't watched does nothing.
    pub fn unwatch(&self, file: &Path) {
        {
            let mut files = self.files.lock().unwrap_or_else(|e| e.into_inner());
            let Some(count) = files.get_mut(file) else { return };
            *count -= 1;
            if *count == 0 {
                files.remove(file);
            }
        }
        let folder = folder_of(file);
        let mut folders = self.folders.lock().unwrap_or_else(|e| e.into_inner());
        let Some(count) = folders.get_mut(&folder) else { return };
        *count -= 1;
        if *count == 0 {
            folders.remove(&folder);
            // Best effort: the folder may be gone already, which ends the watch anyway.
            let _ = self.watcher.lock().unwrap_or_else(|e| e.into_inner()).unwatch(&folder);
        }
    }
}

/// The folder `file` is in.
fn folder_of(file: &Path) -> PathBuf {
    file.parent().map_or_else(|| PathBuf::from("/"), Path::to_path_buf)
}
