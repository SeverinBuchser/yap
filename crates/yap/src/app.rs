//! The window: the Tauri commands the page calls to open a Session, send it input and resize it,
//! and to read the files of its Project for Viewers. The Session's output streams to the page as
//! raw bytes over a Tauri `Channel`, and so do the files.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::ipc::{Channel, InvokeResponseBody, Response};
use tauri::{AppHandle, State};

use yap_core::{Change, FileWatch, Program, Project, Session, Size};

/// The open Sessions, by the id the page knows them by.
#[derive(Default)]
struct Sessions {
    next_id: AtomicU32,
    open: Mutex<HashMap<u32, Arc<Session>>>,
}

impl Sessions {
    /// Session `id`, taken out of the map so the lock is held only for the lookup.
    fn get(&self, id: u32) -> Result<Arc<Session>, String> {
        let open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        open.get(&id).cloned().ok_or_else(|| format!("there is no Session {id}"))
    }
}

/// The Projects the page has been told about, by root. The page names a Project by its root, and
/// yap reads files only from one of these: the page can't make up a root of its own.
#[derive(Default)]
struct Projects {
    known: Mutex<HashMap<PathBuf, Project>>,
    /// Reports changes to the files open in Viewers, once the page asks for them.
    watch: Mutex<Option<FileWatch>>,
}

impl Projects {
    /// The Project at `root`, if the page was told about it.
    fn get(&self, root: &str) -> Result<Project, String> {
        let known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        known.get(&PathBuf::from(root)).cloned().ok_or_else(|| format!("{root} isn't a Project yap opened"))
    }

    /// Remembers `project` and returns it.
    fn remember(&self, project: Project) -> Project {
        let mut known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        known.entry(project.root().to_path_buf()).or_insert(project).clone()
    }

    /// The Project and path inside it of `full`, a path a FileWatch reported.
    fn find_file(&self, full: &std::path::Path) -> Option<(String, String)> {
        let known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        known.keys().find_map(|root| {
            let inside = full.strip_prefix(root).ok()?;
            let path = inside.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
            Some((root.to_string_lossy().into_owned(), path))
        })
    }
}

/// Starts the app and blocks until it quits.
pub(crate) fn run() {
    let result = tauri::Builder::default()
        .manage(Sessions::default())
        .manage(Arc::new(Projects::default()))
        .invoke_handler(tauri::generate_handler![
            open_session,
            write_session,
            resize_session,
            session_project,
            locate_paths,
            project_files,
            file_change,
            read_file,
            read_original,
            watch_files,
            watch_file,
            unwatch_file,
        ])
        .run(tauri::generate_context!());
    if let Err(e) = result {
        eprintln!("yap: can't start the app: {e}");
        std::process::exit(1);
    }
}

/// Opens a Session running the user's login shell in a grid of `rows` by `cols`, and returns its
/// id. Output goes to `output` as raw bytes. yap has one window with one Session for now, so it
/// quits when the shell exits, as closing the last tab would.
#[tauri::command]
async fn open_session(
    app: AppHandle,
    sessions: State<'_, Sessions>,
    rows: u16,
    cols: u16,
    output: Channel<InvokeResponseBody>,
) -> Result<u32, String> {
    let session = Session::start(
        &Program::login_shell(),
        Size { rows, cols },
        // Raw bytes, not JSON: Claude Code redraws often, and xterm.js reassembles UTF-8 split
        // across chunks itself.
        move |bytes| {
            // Best effort: the page is gone only while the app is quitting.
            let _ = output.send(InvokeResponseBody::Raw(bytes.to_vec()));
        },
        move |_code| app.exit(0),
    )
    .map_err(|e| e.to_string())?;
    let id = sessions.next_id.fetch_add(1, Ordering::Relaxed);
    sessions.open.lock().unwrap_or_else(|e| e.into_inner()).insert(id, Arc::new(session));
    Ok(id)
}

/// Sends what the user typed or pasted to Session `id`. `binary` input (some mouse reports)
/// carries one byte per character, as xterm.js's `onBinary` gives it.
///
/// Sync, so commands run in the order the page sent them: async ones may overtake each other and
/// scramble fast typing. It doesn't block, because `Session::write` only queues.
#[tauri::command]
fn write_session(sessions: State<'_, Sessions>, id: u32, data: String, binary: bool) -> Result<(), String> {
    let bytes: Vec<u8> = if binary {
        // Each char is one byte by xterm.js's contract; truncating is what it expects.
        data.chars().map(|c| c as u8).collect()
    } else {
        data.into_bytes()
    };
    sessions.get(id)?.write(&bytes).map_err(|e| e.to_string())
}

/// Tells Session `id` the page now fits `rows` by `cols`.
#[tauri::command]
fn resize_session(sessions: State<'_, Sessions>, id: u32, rows: u16, cols: u16) -> Result<(), String> {
    sessions.get(id)?.resize(Size { rows, cols }).map_err(|e| e.to_string())
}

/// The Project Session `id` is in, as the page sees it.
#[derive(Serialize)]
struct ProjectInfo {
    /// The Project's root, which names it in every other command.
    root: String,
}

/// Finds the Project Session `id` is in right now: the git repository of its Working directory,
/// or that folder itself.
#[tauri::command]
async fn session_project(
    sessions: State<'_, Sessions>,
    projects: State<'_, Arc<Projects>>,
    id: u32,
) -> Result<ProjectInfo, String> {
    let project = current_project(&sessions, &projects, id)?;
    Ok(ProjectInfo { root: project.root().to_string_lossy().into_owned() })
}

/// For each of `paths`, as Session `id` printed them, its path in the Session's Project if it
/// names a file there, else `None`. The page uses it to turn paths in the terminal into links.
#[tauri::command]
async fn locate_paths(
    sessions: State<'_, Sessions>,
    projects: State<'_, Arc<Projects>>,
    id: u32,
    paths: Vec<String>,
) -> Result<LocatedPaths, String> {
    let dir = sessions.get(id)?.working_dir().ok_or("can't tell which folder the Session is in")?;
    let project = projects.remember(Project::find(&dir).map_err(|e| e.to_string())?);
    let found = paths.iter().map(|printed| project.locate(printed, &dir)).collect();
    Ok(LocatedPaths { root: project.root().to_string_lossy().into_owned(), found })
}

/// What `locate_paths` found, and in which Project.
#[derive(Serialize)]
struct LocatedPaths {
    root: String,
    found: Vec<Option<String>>,
}

/// A file of a Project, as the page sees it.
#[derive(Serialize)]
struct FileInfo {
    path: String,
    change: Option<&'static str>,
}

/// Every file in the Project at `root`, with its Change, for the file search.
#[tauri::command]
async fn project_files(projects: State<'_, Arc<Projects>>, root: String) -> Result<Vec<FileInfo>, String> {
    let files = projects.get(&root)?.files().map_err(|e| e.to_string())?;
    Ok(files.into_iter().map(|f| FileInfo { path: f.path, change: f.change.map(change_name) }).collect())
}

/// The Change of the file at `path` in the Project at `root`: `"added"`, `"modified"`,
/// `"deleted"`, or `null`.
#[tauri::command]
async fn file_change(
    projects: State<'_, Arc<Projects>>,
    root: String,
    path: String,
) -> Result<Option<&'static str>, String> {
    Ok(projects.get(&root)?.change(&path).map_err(|e| e.to_string())?.map(change_name))
}

/// The bytes of the file at `path` in the Project at `root`, as raw bytes.
#[tauri::command]
async fn read_file(projects: State<'_, Arc<Projects>>, root: String, path: String) -> Result<Response, String> {
    Ok(Response::new(projects.get(&root)?.read(&path).map_err(|e| e.to_string())?))
}

/// The bytes the file at `path` had in the last commit, as raw bytes: none when it wasn't in it,
/// which the page shows as every line added.
#[tauri::command]
async fn read_original(projects: State<'_, Arc<Projects>>, root: String, path: String) -> Result<Response, String> {
    let original = projects.get(&root)?.original(&path).map_err(|e| e.to_string())?;
    Ok(Response::new(original.unwrap_or_default()))
}

/// A watched file that changed on disk.
#[derive(Clone, Serialize)]
struct FileChanged {
    root: String,
    path: String,
}

/// Starts reporting changes to watched files to `changes`. The page calls it once, before
/// `watch_file`.
#[tauri::command]
fn watch_files(projects: State<'_, Arc<Projects>>, changes: Channel<FileChanged>) -> Result<(), String> {
    let known = Arc::clone(&projects);
    let watch = FileWatch::new(move |full| {
        let Some((root, path)) = known.find_file(full) else { return };
        // Best effort: the page is gone only while the app is quitting.
        let _ = changes.send(FileChanged { root, path });
    })
    .map_err(|e| e.to_string())?;
    *projects.watch.lock().unwrap_or_else(|e| e.into_inner()) = Some(watch);
    Ok(())
}

/// Starts watching the file at `path` in the Project at `root`. Each `watch_file` needs its own
/// `unwatch_file`.
#[tauri::command]
fn watch_file(projects: State<'_, Arc<Projects>>, root: String, path: String) -> Result<(), String> {
    let full = projects.get(&root)?.full_path(&path).map_err(|e| e.to_string())?;
    let watch = projects.watch.lock().unwrap_or_else(|e| e.into_inner());
    watch.as_ref().ok_or("call watch_files first")?.watch(&full).map_err(|e| e.to_string())
}

/// Stops one `watch_file` of the file at `path` in the Project at `root`.
#[tauri::command]
fn unwatch_file(projects: State<'_, Arc<Projects>>, root: String, path: String) -> Result<(), String> {
    let full = projects.get(&root)?.full_path(&path).map_err(|e| e.to_string())?;
    if let Some(watch) = projects.watch.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        watch.unwatch(&full);
    }
    Ok(())
}

/// The Project Session `id` is in right now, remembered so the page can name it by its root.
fn current_project(sessions: &Sessions, projects: &Projects, id: u32) -> Result<Project, String> {
    let dir = sessions.get(id)?.working_dir().ok_or("can't tell which folder the Session is in")?;
    Ok(projects.remember(Project::find(&dir).map_err(|e| e.to_string())?))
}

/// How the page names `change`.
fn change_name(change: Change) -> &'static str {
    match change {
        Change::Added => "added",
        Change::Modified => "modified",
        Change::Deleted => "deleted",
    }
}
