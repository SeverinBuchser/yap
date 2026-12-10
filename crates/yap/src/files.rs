//! The Tauri commands the page reads the Workspace's files with, for Viewers and the search. The
//! History reads its commits in a Backend of its own (ADR 0016). The page names a file by the root of its Place and its path in it,
//! or, for a file outside the Workspace (#24), by an empty root and its absolute path.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tauri::State;
use tauri::ipc::{Channel, Response};

use yap_core::{Change, FileAt, FileWatch, FindQuery, FoundMatch, Place, check_outside, read_outside, reference_path};

use crate::terminals::Sessions;
use crate::windows::{Win, Window};

/// The Place at `root`, if it's in the window's Workspace.
fn place(window: &Window, root: &str) -> Result<Place, String> {
    window.workspace().place(Path::new(root)).map_err(|e| e.to_string())
}

/// Whether the page names a file outside the Workspace: with no root (#24). Which file it is, and
/// whether a Card may show it, the core says (`check_outside`).
fn outside(root: &str) -> bool {
    root.is_empty()
}

/// A file of the Workspace, as the page sees it.
#[derive(Serialize)]
pub(crate) struct FileInfo {
    root: String,
    path: String,
    change: Option<&'static str>,
}

/// Every file in the Workspace, with its Change, for the file search.
#[tauri::command]
pub(crate) async fn workspace_files(window: Win) -> Result<Vec<FileInfo>, String> {
    let files = window.workspace().files().into_iter();
    Ok(files
        .map(|f| FileInfo {
            root: f.root.to_string_lossy().into_owned(),
            path: f.path,
            change: f.change.map(change_name),
        })
        .collect())
}

/// The Change of the file at `path` in the Place at `root`: `"added"`, `"modified"`,
/// `"deleted"`, or `null`.
#[tauri::command]
pub(crate) async fn file_change(window: Win, root: String, path: String) -> Result<Option<&'static str>, String> {
    if outside(&root) {
        return Ok(None);
    }
    Ok(place(&window, &root)?.change(&path).map_err(|e| e.to_string())?.map(change_name))
}

/// The bytes of the file at `path` in the Place at `root`, as raw bytes.
#[tauri::command]
pub(crate) async fn read_file(window: Win, root: String, path: String) -> Result<Response, String> {
    if outside(&root) {
        return Ok(Response::new(read_outside(Path::new(&path)).map_err(|e| e.to_string())?));
    }
    Ok(Response::new(place(&window, &root)?.read(&path).map_err(|e| e.to_string())?))
}

/// The bytes the file at `path` had in the last commit, as raw bytes: none when it wasn't in it,
/// which the page shows as every line added.
#[tauri::command]
pub(crate) async fn read_original(window: Win, root: String, path: String) -> Result<Response, String> {
    if outside(&root) {
        return Ok(Response::new(Vec::new()));
    }
    let original = place(&window, &root)?.original(&path).map_err(|e| e.to_string())?;
    Ok(Response::new(original.unwrap_or_default()))
}

/// The files open in Viewers.
#[derive(Default)]
pub(crate) struct Watched {
    /// Reports their changes, once the page asks for them.
    watch: Mutex<Option<FileWatch>>,
    /// How the page names each file it watched, by where it is on disk.
    names: Mutex<HashMap<PathBuf, WatchedFile>>,
}

/// A file, as the page names it.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct WatchedFile {
    root: String,
    path: String,
}

/// Starts reporting changes to watched files to `changes`. The page calls it once, before
/// `watch_file`.
#[tauri::command]
pub(crate) fn watch_files(window: Win, changes: Channel<WatchedFile>) -> Result<(), String> {
    let watched = &window.watched;
    let known = Arc::clone(watched);
    let watch = FileWatch::new(move |full| {
        let Some(file) = known.names.lock().unwrap_or_else(|e| e.into_inner()).get(full).cloned() else { return };
        // Best effort: the page is gone only while the app is quitting.
        let _ = changes.send(file);
    })
    .map_err(|e| e.to_string())?;
    *watched.watch.lock().unwrap_or_else(|e| e.into_inner()) = Some(watch);
    Ok(())
}

/// Starts watching the file at `path` in the Place at `root`. Each `watch_file` needs its own
/// `unwatch_file`.
#[tauri::command]
pub(crate) async fn watch_file(window: Win, root: String, path: String) -> Result<(), String> {
    let full = if outside(&root) {
        check_outside(Path::new(&path)).map_err(|e| e.to_string())?
    } else {
        place(&window, &root)?.full_path(&path).map_err(|e| e.to_string())?
    };
    let watched = &window.watched;
    let watch = watched.watch.lock().unwrap_or_else(|e| e.into_inner());
    watch.as_ref().ok_or("call watch_files first")?.watch(&full).map_err(|e| e.to_string())?;
    watched.names.lock().unwrap_or_else(|e| e.into_inner()).insert(full, WatchedFile { root, path });
    Ok(())
}

/// Stops one `watch_file` of the file at `path` in the Place at `root`, which may have left the
/// Workspace since. A file that isn't watched is left alone.
#[tauri::command]
pub(crate) fn unwatch_file(window: Win, root: String, path: String) {
    let full = if outside(&root) {
        // As `watch_file` watched it; a file that's gone can't be resolved, and is named as it was.
        check_outside(Path::new(&path)).unwrap_or_else(|_| PathBuf::from(&path))
    } else {
        PathBuf::from(root).join(path)
    };
    if let Some(watch) = window.watched.watch.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        watch.unwatch(&full);
    }
}

/// The file at `path`, seen from the Place at `root` (or from nowhere, for a file outside the
/// Workspace, whose `path` is absolute): the root of the Place it belongs to, which may be another
/// one, and its path in it, or an empty root and its absolute path when it's outside the Workspace.
/// A link in a file may lead anywhere.
#[tauri::command]
pub(crate) async fn resolve_file(window: Win, root: String, path: String) -> Result<(PathBuf, String), String> {
    let from = if outside(&root) { PathBuf::new() } else { place(&window, &root)?.root().to_path_buf() };
    match window.workspace().file_at(&from.join(path)).map_err(|e| e.to_string())? {
        FileAt::Inside { place, path } => Ok((place.root().to_path_buf(), path)),
        FileAt::Outside(path) => Ok((PathBuf::new(), path.to_string_lossy().into_owned())),
    }
}

/// The path of each of `files` as an Agent can open it: the Agent in Session `session`, or, with
/// `fresh`, one in a new Terminal, which starts in the Workspace root. With neither, the paths are
/// absolute.
#[tauri::command]
pub(crate) async fn reference_paths(
    window: Win,
    sessions: State<'_, Arc<Sessions>>,
    session: Option<u32>,
    fresh: bool,
    files: Vec<WatchedFile>,
) -> Result<Vec<String>, String> {
    let dir = if fresh {
        Some(window.workspace().root().to_path_buf())
    } else {
        session.and_then(|id| sessions.get(id).ok()?.working_dir())
    };
    let full =
        |f: &WatchedFile| if f.path.is_empty() { PathBuf::from(&f.root) } else { Path::new(&f.root).join(&f.path) };
    Ok(files.iter().map(|f| reference_path(&full(f), dir.as_deref())).collect())
}

/// How the page names `change`.
fn change_name(change: Change) -> &'static str {
    match change {
        Change::Added => "added",
        Change::Modified => "modified",
        Change::Deleted => "deleted",
    }
}

/// What was found in the Workspace, as the page shows it.
#[derive(Serialize)]
pub(crate) struct FoundInfo {
    files: Vec<FoundFileInfo>,
    more: bool,
}

/// A file with matches, as the page shows it.
#[derive(Serialize)]
struct FoundFileInfo {
    root: String,
    path: String,
    change: Option<&'static str>,
    matches: Vec<FoundMatchInfo>,
}

/// A match, as the page shows it: see `FoundMatch`.
#[derive(Serialize)]
struct FoundMatchInfo {
    line: usize,
    start: usize,
    end: usize,
    before: String,
    text: String,
    after: String,
}

/// Finds `text` in the Workspace's files, or in the Places at `roots` only.
#[tauri::command]
pub(crate) async fn find_text(
    window: Win,
    text: String,
    match_case: bool,
    regex: bool,
    roots: Option<Vec<PathBuf>>,
) -> Result<FoundInfo, String> {
    let (workspace, finds) = (window.workspace(), Arc::clone(&window.finds));
    let this = finds.fetch_add(1, Ordering::Relaxed) + 1;
    let query = FindQuery { text, match_case, regex, roots };
    let cancelled = move || finds.load(Ordering::Relaxed) != this;
    let found = tauri::async_runtime::spawn_blocking(move || workspace.find(&query, cancelled))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    let matches = |found: Vec<FoundMatch>| -> Vec<FoundMatchInfo> {
        let info = |FoundMatch { line, start, end, before, text, after }| FoundMatchInfo {
            line,
            start,
            end,
            before,
            text,
            after,
        };
        found.into_iter().map(info).collect()
    };
    let files = found.files.into_iter().map(|f| FoundFileInfo {
        root: f.root.to_string_lossy().into_owned(),
        path: f.path,
        change: f.change.map(change_name),
        matches: matches(f.matches),
    });
    Ok(FoundInfo { files: files.collect(), more: found.more })
}
