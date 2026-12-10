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
    /// The folders watched for every file in them, as `watch_folder` asks, shared with the thread
    /// that reports changes.
    whole: Arc<Mutex<HashMap<PathBuf, usize>>>,
    /// How many watched files and folders each watched folder holds.
    folders: Mutex<HashMap<PathBuf, usize>>,
}

impl FileWatch {
    /// A FileWatch that calls `on_change` with the path of a watched file each time it's written,
    /// created, replaced or deleted. One save can call it more than once. It runs on a thread of
    /// its own.
    pub fn new(on_change: impl Fn(&Path) + Send + 'static) -> Result<Self, WatchError> {
        let files: Arc<Mutex<HashMap<PathBuf, usize>>> = Arc::default();
        let watched = Arc::clone(&files);
        let whole: Arc<Mutex<HashMap<PathBuf, usize>>> = Arc::default();
        let listed = Arc::clone(&whole);
        let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            // Best effort: an error here is the OS dropping events, and the next save reports again.
            let Ok(event) = event else { return };
            if matches!(event.kind, EventKind::Access(_)) {
                return;
            }
            let changed: Vec<PathBuf> = {
                let files = watched.lock().unwrap_or_else(|e| e.into_inner());
                let whole = listed.lock().unwrap_or_else(|e| e.into_inner());
                let in_whole = |path: &Path| path.parent().is_some_and(|folder| whole.contains_key(folder));
                event.paths.into_iter().filter(|path| files.contains_key(path) || in_whole(path)).collect()
            };
            for path in changed {
                on_change(&path);
            }
        })
        .map_err(|e| WatchError::Start(e.to_string()))?;
        Ok(Self { watcher: Mutex::new(watcher), files, whole, folders: Mutex::default() })
    }

    /// Starts reporting changes to `file`, given with every link resolved, as the OS reports paths.
    /// Watching a file twice needs two `unwatch` calls to stop.
    pub fn watch(&self, file: &Path) -> Result<(), WatchError> {
        self.hold(&folder_of(file), file)?;
        *self.files.lock().unwrap_or_else(|e| e.into_inner()).entry(file.to_path_buf()).or_default() += 1;
        Ok(())
    }

    /// Starts reporting changes to every file in `folder`, given with every link resolved, even
    /// the ones that aren't there yet. Watching a folder twice needs two `unwatch_folder` calls to
    /// stop.
    pub fn watch_folder(&self, folder: &Path) -> Result<(), WatchError> {
        self.hold(folder, folder)?;
        *self.whole.lock().unwrap_or_else(|e| e.into_inner()).entry(folder.to_path_buf()).or_default() += 1;
        Ok(())
    }

    /// Stops one `watch_folder` of `folder`. Unwatching a folder that isn't watched does nothing.
    pub fn unwatch_folder(&self, folder: &Path) {
        {
            let mut whole = self.whole.lock().unwrap_or_else(|e| e.into_inner());
            let Some(count) = whole.get_mut(folder) else { return };
            *count -= 1;
            if *count == 0 {
                whole.remove(folder);
            }
        }
        self.release(folder);
    }

    /// Counts one more user of `folder` for the OS watch, which `path` asked for.
    fn hold(&self, folder: &Path, path: &Path) -> Result<(), WatchError> {
        let mut folders = self.folders.lock().unwrap_or_else(|e| e.into_inner());
        if !folders.contains_key(folder) {
            let mut watcher = self.watcher.lock().unwrap_or_else(|e| e.into_inner());
            watcher
                .watch(folder, RecursiveMode::NonRecursive)
                .map_err(|e| WatchError::Watch { path: path.to_path_buf(), message: e.to_string() })?;
        }
        *folders.entry(folder.to_path_buf()).or_default() += 1;
        Ok(())
    }

    /// Counts one user less of `folder` for the OS watch, ending it with the last.
    fn release(&self, folder: &Path) {
        let mut folders = self.folders.lock().unwrap_or_else(|e| e.into_inner());
        let Some(count) = folders.get_mut(folder) else { return };
        *count -= 1;
        if *count == 0 {
            folders.remove(folder);
            // Best effort: the folder may be gone already, which ends the watch anyway.
            let _ = self.watcher.lock().unwrap_or_else(|e| e.into_inner()).unwatch(folder);
        }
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
        self.release(&folder_of(file));
    }
}

/// The folder `file` is in.
fn folder_of(file: &Path) -> PathBuf {
    file.parent().map_or_else(|| PathBuf::from("/"), Path::to_path_buf)
}
