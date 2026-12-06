//! The window: it owns the Project (ADR 0004), starts the CLI's endpoint, and holds the Tauri
//! commands the page calls to read the Project's files for Viewers and its commits for the History.
//! The Terminals' commands are in `terminals`, the CLI's in `remote`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::ipc::{Channel, Response};
use tauri::{AppHandle, Manager, State};

use yap_core::server::Server;
use yap_core::{Change, Commit, CommitFile, FileWatch, Project, ShellIntegration, Waits};

use crate::remote::{self, Remote};
use crate::terminals::{self, Launch, Sessions};

/// The window's Project, and how its Terminals start.
pub(crate) struct Window {
    pub(crate) project: Project,
    pub(crate) launch: Launch,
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
    fn find_file(&self, full: &Path) -> Option<(String, String)> {
        let known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        known.keys().find_map(|root| {
            let inside = full.strip_prefix(root).ok()?;
            let path = inside.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
            Some((root.to_string_lossy().into_owned(), path))
        })
    }
}

/// Starts the app with `folder`'s Project and blocks until it quits. Without a folder, the
/// Project is the folder yap was started from, or your home folder when Finder or the Dock started
/// it (in `/`).
pub(crate) fn run(folder: Option<PathBuf>) {
    let project = match open_project(folder) {
        Ok(project) => project,
        Err(e) => {
            eprintln!("yap: {e}");
            std::process::exit(1);
        }
    };
    let sessions = Arc::new(Sessions::default());
    let waits = Arc::new(Waits::new());
    let projects = Arc::new(Projects::default());
    projects.remember(project.clone());
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .setup({
            let (sessions, waits) = (Arc::clone(&sessions), Arc::clone(&waits));
            move |app| {
                let launch = Launch { integration: integration(), plugin: plugin(app.handle()) };
                app.manage(Window { project: project.clone(), launch });
                let remote = Arc::new(Remote::new(app.handle().clone(), project, sessions));
                app.manage(Arc::clone(&remote));
                serve(remote, waits);
                Ok(())
            }
        })
        .manage(sessions)
        .manage(waits)
        .manage(projects)
        .invoke_handler(tauri::generate_handler![
            terminals::open_session,
            terminals::close_session,
            terminals::write_session,
            terminals::resize_session,
            terminals::session_running,
            terminals::send_prompt,
            terminals::cancel_queue,
            terminals::seen_session,
            terminals::locate_paths,
            remote::listen_remote,
            remote::reply_wait,
            remote::close_wait,
            remote::notify,
            quit,
            window_project,
            project_files,
            file_change,
            read_file,
            read_original,
            watch_files,
            watch_file,
            unwatch_file,
            project_log,
            commit_files,
            uncommitted_files,
            read_at,
            read_before,
            project_branch,
        ])
        .run(tauri::generate_context!());
    if let Err(e) = result {
        eprintln!("yap: can't start the app: {e}");
        std::process::exit(1);
    }
}

/// The Project of `folder`, or of the folder yap started in, or of your home folder.
fn open_project(folder: Option<PathBuf>) -> Result<Project, String> {
    if let Some(folder) = folder {
        return Project::find(&folder).map_err(|e| e.to_string());
    }
    let started_in = std::env::current_dir().ok().filter(|dir| dir.parent().is_some());
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let dir = started_in.or(home).ok_or("can't tell which folder to open: HOME isn't set")?;
    Project::find(&dir).map_err(|e| e.to_string())
}

/// Starts the CLI's endpoint on a thread of its own. Best effort: without it yap still works, only
/// the CLI can't reach it, which is what a second yap on the same port gets.
fn serve(remote: Arc<Remote>, waits: Arc<Waits>) {
    match Server::bind(crate::cli::port()) {
        Ok(server) => {
            std::thread::spawn(move || server.serve(remote, waits));
        }
        Err(e) => eprintln!("yap: {e}"),
    }
}

/// Installs the shell integration in yap's own temp folder (ADR 0003). Best effort: without it
/// Terminals still run, only Prompts can't start an Agent at the shell's prompt.
fn integration() -> Option<ShellIntegration> {
    let dir = std::env::temp_dir().join(format!("yap-{}", yap_core::VERSION));
    ShellIntegration::install(&dir).inspect_err(|e| eprintln!("yap: {e}")).ok()
}

/// The folder of yap's Claude Code plugin (ADR 0006): the repository's copy in a dev build, so
/// changes to the skill show at once, else the one bundled with the app.
fn plugin(app: &AppHandle) -> Option<PathBuf> {
    let dir = if cfg!(debug_assertions) {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugin")
    } else {
        app.path().resource_dir().ok()?.join("plugin")
    };
    // Best effort: without it, Claude in yap only lacks the yap skill.
    let dir = dir.canonicalize().inspect_err(|e| eprintln!("yap: can't find yap's plugin: {e}")).ok()?;
    Some(dir)
}

/// Quits yap. The page calls it when the last Terminal has closed.
#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0);
}

/// The Project, as the page sees it.
#[derive(Serialize)]
struct ProjectInfo {
    /// The Project's root, which names it in every other command.
    root: String,
    /// The Agent a Prompt starts at a shell's prompt.
    agent: &'static str,
}

/// The window's Project, and the Agent its Prompts start.
#[tauri::command]
fn window_project(window: State<'_, Window>) -> ProjectInfo {
    ProjectInfo { root: window.project.root().to_string_lossy().into_owned(), agent: yap_core::DEFAULT_AGENT }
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

/// How the page names `change`.
fn change_name(change: Change) -> &'static str {
    match change {
        Change::Added => "added",
        Change::Modified => "modified",
        Change::Deleted => "deleted",
    }
}

/// A commit, as the page sees it.
#[derive(Serialize)]
struct CommitInfo {
    hash: String,
    short: String,
    author: String,
    date: String,
    subject: String,
    body: String,
    refs: Vec<String>,
    root: bool,
}

impl From<Commit> for CommitInfo {
    fn from(c: Commit) -> Self {
        Self {
            hash: c.hash,
            short: c.short,
            author: c.author,
            date: c.date,
            subject: c.subject,
            body: c.body,
            refs: c.refs,
            root: c.root,
        }
    }
}

/// A file a commit touched, as the page sees it: `lines` is `[added, removed]`, or `null` for a
/// binary file.
#[derive(Serialize)]
struct CommitFileInfo {
    path: String,
    change: &'static str,
    lines: Option<(u32, u32)>,
}

impl From<CommitFile> for CommitFileInfo {
    fn from(f: CommitFile) -> Self {
        Self { path: f.path, change: change_name(f.change), lines: f.lines }
    }
}

/// The commits of the Project at `root`, newest first; with `path`, only those that changed it.
#[tauri::command]
async fn project_log(
    projects: State<'_, Arc<Projects>>,
    root: String,
    path: Option<String>,
) -> Result<Vec<CommitInfo>, String> {
    let log = projects.get(&root)?.log(path.as_deref()).map_err(|e| e.to_string())?;
    Ok(log.into_iter().map(CommitInfo::from).collect())
}

/// The files commit `hash` of the Project at `root` changed.
#[tauri::command]
async fn commit_files(
    projects: State<'_, Arc<Projects>>,
    root: String,
    hash: String,
) -> Result<Vec<CommitFileInfo>, String> {
    let files = projects.get(&root)?.commit_files(&hash).map_err(|e| e.to_string())?;
    Ok(files.into_iter().map(CommitFileInfo::from).collect())
}

/// The uncommitted Changes of the Project at `root`, as files with their lines.
#[tauri::command]
async fn uncommitted_files(projects: State<'_, Arc<Projects>>, root: String) -> Result<Vec<CommitFileInfo>, String> {
    let files = projects.get(&root)?.uncommitted().map_err(|e| e.to_string())?;
    Ok(files.into_iter().map(CommitFileInfo::from).collect())
}

/// The bytes of the file at `path` as commit `hash` left it, as raw bytes: none when it wasn't in
/// that commit.
#[tauri::command]
async fn read_at(
    projects: State<'_, Arc<Projects>>,
    root: String,
    hash: String,
    path: String,
) -> Result<Response, String> {
    let bytes = projects.get(&root)?.read_at(&hash, &path).map_err(|e| e.to_string())?;
    Ok(Response::new(bytes.unwrap_or_default()))
}

/// The bytes of the file at `path` just before commit `hash`, as raw bytes: none when it wasn't
/// there.
#[tauri::command]
async fn read_before(
    projects: State<'_, Arc<Projects>>,
    root: String,
    hash: String,
    path: String,
) -> Result<Response, String> {
    let bytes = projects.get(&root)?.read_before(&hash, &path).map_err(|e| e.to_string())?;
    Ok(Response::new(bytes.unwrap_or_default()))
}

/// The branch checked out in the Project at `root`, or `null` outside git.
#[tauri::command]
async fn project_branch(projects: State<'_, Arc<Projects>>, root: String) -> Result<Option<String>, String> {
    Ok(projects.get(&root)?.branch())
}
