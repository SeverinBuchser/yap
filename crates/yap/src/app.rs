//! The window: it owns the Workspace (ADR 0004) and starts the CLI's endpoint. The Tauri commands
//! the page calls are in `files` (files and the History), `terminals` (Sessions) and `remote` (what
//! the CLI asked for).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use yap_core::server::Server;
use yap_core::{OpenWorkspace, ShellIntegration, Waits, Workspace, create_settings, settings_file, step_zoom};

use crate::files::{self, Watched};
use crate::remote::{self, Remote};
use crate::terminals::{self, Launch, Sessions};

/// The window's Workspace, and how its Terminals start.
pub(crate) struct Window {
    pub(crate) open: Arc<OpenWorkspace>,
    pub(crate) launch: Launch,
    /// The zoom you chose with ⌘+ and ⌘−, in percent, until ⌘0 goes back to the Settings'.
    zoom: Mutex<Option<f64>>,
}

impl Window {
    /// The window's Workspace right now.
    pub(crate) fn workspace(&self) -> Arc<Workspace> {
        self.open.workspace()
    }

    /// The window's zoom, in percent.
    fn zoom(&self) -> f64 {
        self.zoom.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or_else(|| self.open.settings().zoom)
    }
}

/// Starts the app with the folder or Workspace file `path` and blocks until it quits. Without one, the
/// Workspace is the folder yap was started from, or your home folder when Finder or the Dock started
/// it (in `/`).
pub(crate) fn run(path: Option<PathBuf>) {
    let open = match open_workspace(path) {
        Ok(open) => open,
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
                app.manage(Window { open: Arc::clone(&open), launch, zoom: Mutex::default() });
                let remote = Arc::new(Remote::new(app.handle().clone(), Arc::clone(&open), sessions));
                app.manage(Arc::clone(&remote));
                apply_zoom(app.handle());
                follow(&open, app.handle(), &remote);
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
            zoom,
            edit_settings,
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

/// The Workspace of `path`, or of the folder yap started in, or of your home folder.
fn open_workspace(path: Option<PathBuf>) -> Result<Arc<OpenWorkspace>, String> {
    let settings = settings_file(cfg!(debug_assertions), |key| std::env::var(key).ok());
    if let Some(folder) = settings.as_deref().and_then(Path::parent) {
        // Best effort: edits to your settings file can only be followed in a folder that's there.
        let _ = std::fs::create_dir_all(folder);
    }
    let started_in = std::env::current_dir().ok().filter(|dir| dir.parent().is_some());
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let path = path.or(started_in).or(home).ok_or("can't tell which folder to open: HOME isn't set")?;
    OpenWorkspace::open(&path, settings).map_err(|e| e.to_string())
}

/// Keeps the window on its Workspace and Settings as they change, and says what's wrong with them.
fn follow(open: &Arc<OpenWorkspace>, app: &AppHandle, remote: &Arc<Remote>) {
    let (app, remote, following) = (app.clone(), Arc::clone(remote), Arc::downgrade(open));
    let before = Mutex::new(open.settings().zoom);
    open.listen(move |notices| {
        for notice in notices {
            remote.notice(notice);
        }
        let Some(open) = following.upgrade() else { return };
        let zoom = open.settings().zoom;
        let before = std::mem::replace(&mut *before.lock().unwrap_or_else(|e| e.into_inner()), zoom);
        // A new zoom in the Settings applies over one you chose.
        if zoom != before {
            *app.state::<Window>().zoom.lock().unwrap_or_else(|e| e.into_inner()) = None;
            apply_zoom(&app);
        }
        remote.workspace_changed();
    });
}

/// Draws the window at its zoom.
fn apply_zoom(app: &AppHandle) {
    let Some(webview) = app.get_webview_window("main") else { return };
    // Best effort: the window stays as it was.
    let _ = webview.set_zoom(app.state::<Window>().zoom() / 100.0).inspect_err(|e| eprintln!("yap: can't zoom: {e}"));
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

/// Zooms the window `steps` steps in (out, when negative), or back to the Settings' zoom when 0.
#[tauri::command]
fn zoom(app: AppHandle, window: State<'_, Window>, steps: i32) {
    let zoom = (steps != 0).then(|| step_zoom(window.zoom(), steps));
    *window.zoom.lock().unwrap_or_else(|e| e.into_inner()) = zoom;
    apply_zoom(&app);
}

/// Opens your settings file in the system's default text editor, creating it first if needed.
#[tauri::command]
async fn edit_settings() -> Result<(), String> {
    let file = settings_file(cfg!(debug_assertions), |key| std::env::var(key).ok()).ok_or("HOME isn't set")?;
    let error = |e: std::io::Error| format!("can't open {}: {e}", file.display());
    create_settings(&file).map_err(error)?;
    let mut editor = if cfg!(target_os = "macos") {
        let mut open = std::process::Command::new("/usr/bin/open");
        open.arg("-t");
        open
    } else {
        std::process::Command::new("xdg-open")
    };
    let status = editor.arg(&file).status().map_err(error)?;
    if status.success() { Ok(()) } else { Err(format!("no text editor opened {}", file.display())) }
}

/// The Workspace, as the page sees it.
#[derive(Serialize)]
pub(crate) struct WorkspaceInfo {
    /// The Workspace root.
    root: String,
    name: String,
    /// The Agent a Prompt starts at a shell's prompt.
    agent: String,
    font: FontInfo,
    /// The window's zoom, in percent.
    zoom: f64,
    places: Vec<PlaceInfo>,
    scopes: Vec<ScopeInfo>,
}

/// The font the Settings choose, its size being Terminals' only.
#[derive(Serialize)]
struct FontInfo {
    family: String,
    size: f64,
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
    let workspace = window.workspace();
    let settings = window.open.settings();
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
        name: window.open.name(),
        agent: settings.default_agent,
        font: FontInfo { family: settings.font_family, size: settings.font_size },
        zoom: window.zoom(),
        places: infos.collect(),
        scopes: scopes.map(|s| ScopeInfo { name: s.name, roots: s.roots.iter().map(|r| text(r)).collect() }).collect(),
    })
}
