//! The window: it owns the Workspace (ADR 0004) and starts the CLI's endpoint. The Tauri commands
//! the page calls are in `files` (files and the History), `terminals` (Sessions) and `remote` (what
//! the CLI asked for).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use yap_core::server::Server;
use yap_core::{ShellIntegration, Waits, Workspace};

use crate::files::{self, Watched};
use crate::remote::{self, Remote};
use crate::terminals::{self, Launch, Sessions};

/// The window's Workspace, and how its Terminals start.
pub(crate) struct Window {
    pub(crate) workspace: Arc<Workspace>,
    pub(crate) launch: Launch,
}

/// Starts the app with `folder`'s Workspace and blocks until it quits. Without a folder, the
/// Workspace is the folder yap was started from, or your home folder when Finder or the Dock started
/// it (in `/`).
pub(crate) fn run(folder: Option<PathBuf>) {
    let workspace = match open_workspace(folder) {
        Ok(workspace) => Arc::new(workspace),
        Err(e) => {
            eprintln!("yap: {e}");
            std::process::exit(1);
        }
    };
    let sessions = Arc::new(Sessions::default());
    let waits = Arc::new(Waits::new());
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .setup({
            let (sessions, waits) = (Arc::clone(&sessions), Arc::clone(&waits));
            move |app| {
                let launch = Launch { integration: integration(), plugin: plugin(app.handle()) };
                app.manage(Window { workspace: Arc::clone(&workspace), launch });
                let remote = Arc::new(Remote::new(app.handle().clone(), workspace, sessions));
                app.manage(Arc::clone(&remote));
                serve(remote, waits);
                Ok(())
            }
        })
        .manage(sessions)
        .manage(waits)
        .manage(Arc::new(Watched::default()))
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
            window_workspace,
            files::workspace_files,
            files::file_change,
            files::read_file,
            files::read_original,
            files::watch_files,
            files::watch_file,
            files::unwatch_file,
            files::reference_paths,
            files::resolve_file,
            files::history_log,
            files::commit_files,
            files::uncommitted_files,
            files::read_at,
            files::read_before,
            files::history_branch,
        ])
        .run(tauri::generate_context!());
    if let Err(e) = result {
        eprintln!("yap: can't start the app: {e}");
        std::process::exit(1);
    }
}

/// The Workspace of `folder`, or of the folder yap started in, or of your home folder.
fn open_workspace(folder: Option<PathBuf>) -> Result<Workspace, String> {
    if let Some(folder) = folder {
        return Workspace::of_folder(&folder).map_err(|e| e.to_string());
    }
    let started_in = std::env::current_dir().ok().filter(|dir| dir.parent().is_some());
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let dir = started_in.or(home).ok_or("can't tell which folder to open: HOME isn't set")?;
    Workspace::of_folder(&dir).map_err(|e| e.to_string())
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

/// The Workspace, as the page sees it.
#[derive(Serialize)]
pub(crate) struct WorkspaceInfo {
    /// The Workspace root.
    root: String,
    /// The Workspace's name, which is its root's.
    name: String,
    /// The Agent a Prompt starts at a shell's prompt.
    agent: &'static str,
    places: Vec<PlaceInfo>,
    scopes: Vec<ScopeInfo>,
}

/// A Place, as the page sees it: its `root` names it in every other command.
#[derive(Serialize)]
struct PlaceInfo {
    root: String,
    name: String,
    badges: Vec<String>,
    git: bool,
    worktree: bool,
}

/// A part of the Workspace a search can be narrowed to.
#[derive(Serialize)]
struct ScopeInfo {
    name: String,
    roots: Vec<String>,
}

/// The window's Workspace and its Places, and the Agent its Prompts start.
#[tauri::command]
pub(crate) async fn window_workspace(window: State<'_, Window>) -> Result<WorkspaceInfo, String> {
    let workspace = &window.workspace;
    let places = workspace.places();
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let infos = places.members().iter().map(|m| PlaceInfo {
        root: text(m.place.root()),
        name: m.name.clone(),
        badges: m.badges.clone(),
        git: m.place.in_git(),
        worktree: m.worktree.is_some(),
    });
    let scopes = places.scopes().into_iter();
    Ok(WorkspaceInfo {
        root: text(workspace.root()),
        name: workspace.name(),
        agent: yap_core::DEFAULT_AGENT,
        places: infos.collect(),
        scopes: scopes.map(|s| ScopeInfo { name: s.name, roots: s.roots.iter().map(|r| text(r)).collect() }).collect(),
    })
}
