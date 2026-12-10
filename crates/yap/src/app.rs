//! The window: it owns the Workspace (ADR 0004) and starts the CLI's endpoint. The Tauri commands
//! the page calls are in `files` (files and the History), `terminals` (Sessions) and `remote` (what
//! the CLI asked for).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, RunEvent, State, WebviewWindow, WindowEvent};

use yap_core::server::Server;
use yap_core::{
    Frame, Node, OpenWorkspace, Saved, Saver, ShellIntegration, Store, Waits, Workspace, create_settings, data_folder,
    settings_file, step_zoom,
};

use crate::files::{self, Finds, Watched};
use crate::menu;
use crate::remote::{self, Remote};
use crate::terminals::{self, Launch, Sessions};
use crate::update::{self, SelfUpdate};

/// How often yap saves what changed in the window.
const SAVE_INTERVAL: Duration = Duration::from_millis(500);

/// The window's Workspace, and how its Terminals start.
pub(crate) struct Window {
    pub(crate) open: Arc<OpenWorkspace>,
    pub(crate) launch: Launch,
    /// The zoom you chose with ⌘+ and ⌘−, in percent, until ⌘0 goes back to the Settings'.
    zoom: Mutex<Option<f64>>,
    /// The Layout to restore.
    layout: Option<Node>,
    saver: Saver,
}

impl Window {
    /// The window's Workspace right now.
    pub(crate) fn workspace(&self) -> Arc<Workspace> {
        self.open.workspace()
    }

    /// Zooms to `zoom`, or to the Settings' zoom.
    fn set_zoom(&self, zoom: Option<f64>) {
        *self.zoom.lock().unwrap_or_else(|e| e.into_inner()) = zoom;
        self.saver.set_zoom(zoom);
    }

    /// The window's zoom, in percent.
    fn zoom(&self) -> f64 {
        self.zoom.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or_else(|| self.open.settings().zoom)
    }
}

/// Starts the app with the folder or Workspace file `path` and blocks until it quits. Without one, the
/// Workspace is the folder yap was started from, or the one open last when Finder or the Dock started
/// it (in `/`), or `last`: a desktop launcher asked for it, wherever it runs. Everything comes back as
/// it was saved (#11).
pub(crate) fn run(path: Option<PathBuf>, last: bool) {
    let env = |key: &str| std::env::var(key).ok();
    let store =
        Store::new(data_folder(cfg!(debug_assertions), env).unwrap_or_else(|| std::env::temp_dir().join("yap")));
    let open = match open_workspace(path, last, &store) {
        Ok(open) => open,
        Err(e) => {
            eprintln!("yap: {e}");
            std::process::exit(1);
        }
    };
    let (saved, unreadable) = match store.load(&open.identity()) {
        Ok(saved) => (saved.unwrap_or_default(), None),
        Err(e) => (Saved::default(), Some(e.to_string())),
    };
    let sessions = Arc::new(Sessions::default());
    let waits = Arc::new(Waits::new());
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .setup({
            let (sessions, waits) = (Arc::clone(&sessions), Arc::clone(&waits));
            move |app| {
                let launch = Launch { integration: integration(), plugin: plugin(app.handle()) };
                let frame = saved.frame;
                app.manage(Window {
                    open: Arc::clone(&open),
                    launch,
                    zoom: Mutex::new(saved.zoom),
                    layout: saved.layout.clone(),
                    saver: Saver::new(store, saved),
                });
                let remote = Arc::new(Remote::new(app.handle().clone(), Arc::clone(&open), sessions));
                app.manage(Arc::clone(&remote));
                // Linux has no menu bar: yap's bar sits below the system's title bar, and the update
                // is offered in the window's notice.
                let update_item = if cfg!(target_os = "macos") {
                    let (menu, update_item) = menu::build(app.handle())?;
                    app.set_menu(menu)?;
                    update_item
                } else {
                    None
                };
                app.manage(Arc::new(SelfUpdate::new(update_item)));
                restore_frame(app.handle(), frame);
                apply_zoom(app.handle());
                follow(&open, app.handle(), &remote);
                if let Some(unreadable) = unreadable {
                    remote.notice(unreadable);
                }
                serve(remote, waits);
                keep_saving(app.handle().clone());
                update::start_checking(app.handle());
                Ok(())
            }
        })
        .manage(sessions)
        .manage(waits)
        .on_menu_event(|app, event| menu::clicked(app, event.id().as_ref()))
        .manage(Arc::new(Watched::default()))
        .manage(Arc::new(Finds::default()))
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
            window_workspace,
            saved_layout,
            save_layout,
            zoom,
            edit_settings,
            update::install_update,
            update::restart_update,
            update::restart_anyway,
            files::workspace_files,
            files::find_text,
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
        .on_window_event(|window, event| {
            let app = window.app_handle();
            match event {
                WindowEvent::Moved(_) | WindowEvent::Resized(_) => note_frame(app),
                // What's open is what comes back: not what's left once Terminals end.
                WindowEvent::CloseRequested { .. } => save_and_close(app),
                _ => {}
            }
        })
        .build(tauri::generate_context!());
    match result {
        Ok(app) => app.run(|app, event| {
            if let RunEvent::ExitRequested { .. } | RunEvent::Exit = event {
                save_and_close(app);
            }
        }),
        Err(e) => {
            eprintln!("yap: can't start the app: {e}");
            std::process::exit(1);
        }
    }
}

/// The Workspace of `path`, or of the folder yap started in, or the one open last, or of your home
/// folder.
fn open_workspace(path: Option<PathBuf>, last: bool, store: &Store) -> Result<Arc<OpenWorkspace>, String> {
    let settings = settings_file(cfg!(debug_assertions), |key| std::env::var(key).ok());
    if let Some(folder) = settings.as_deref().and_then(Path::parent) {
        // Best effort: edits to your settings file can only be followed in a folder that's there.
        let _ = std::fs::create_dir_all(folder);
    }
    let started_in = std::env::current_dir().ok().filter(|dir| dir.parent().is_some() && !last);
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if path.is_none() && started_in.is_none() {
        // One that no longer opens gives way to your home folder.
        if let Some(open) = store.last().and_then(|last| OpenWorkspace::open(&last, settings.clone()).ok()) {
            return Ok(open);
        }
    }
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
            app.state::<Window>().set_zoom(None);
            apply_zoom(&app);
        }
        remote.workspace_changed();
    });
}

/// Puts the window where it was, on a screen that's connected, and shows it. Best effort: the window
/// stays where the system put it.
fn restore_frame(app: &AppHandle, frame: Option<Frame>) {
    let Some(window) = app.get_webview_window("main") else { return };
    let placed = frame.map_or(Ok(()), |frame| place_window(&window, frame));
    let shown = window.show().and_then(|()| window.set_focus());
    let full = if frame.is_some_and(|f| f.fullscreen) { window.set_fullscreen(true) } else { Ok(()) };
    if let Err(e) = placed.and(shown).and(full) {
        eprintln!("yap: can't restore the window: {e}");
    }
}

fn place_window(window: &WebviewWindow, frame: Frame) -> tauri::Result<()> {
    let screens: Vec<Frame> = window
        .available_monitors()?
        .iter()
        .map(|screen| {
            let at = screen.position().to_logical::<f64>(screen.scale_factor());
            let size = screen.size().to_logical::<f64>(screen.scale_factor());
            Frame { x: at.x, y: at.y, width: size.width, height: size.height, fullscreen: false }
        })
        .collect();
    let frame = frame.on_screen(&screens);
    window.set_position(LogicalPosition::new(frame.x, frame.y))?;
    window.set_size(LogicalSize::new(frame.width, frame.height))
}

/// Remembers where the window is. Best effort: it comes back where it was before.
fn note_frame(app: &AppHandle) {
    let (Some(state), Some(window)) = (app.try_state::<Window>(), app.get_webview_window("main")) else { return };
    let frame = || -> tauri::Result<Frame> {
        let scale = window.scale_factor()?;
        let at = window.outer_position()?.to_logical::<f64>(scale);
        let size = window.inner_size()?.to_logical::<f64>(scale);
        let fullscreen = window.is_fullscreen()?;
        Ok(Frame { x: at.x, y: at.y, width: size.width, height: size.height, fullscreen })
    };
    if let Ok(frame) = frame() {
        state.saver.set_frame(frame);
    }
}

/// Saves the window's state whenever it changed, on a thread of its own.
fn keep_saving(app: AppHandle) {
    std::thread::spawn(move || {
        // Said once, not at every try.
        let mut said = None;
        loop {
            std::thread::sleep(SAVE_INTERVAL);
            let failed = save(&app).err();
            if failed != said {
                failed.iter().for_each(|e| eprintln!("yap: {e}"));
                said = failed;
            }
        }
    });
}

fn save(app: &AppHandle) -> Result<(), String> {
    let (window, sessions) = (app.state::<Window>(), app.state::<Arc<Sessions>>());
    let terminal = |id| sessions.get(id).ok().map(|session| session.restore_point());
    window.saver.save(&window.open.identity(), terminal).map_err(|e| e.to_string())
}

/// Saves the window's state for the last time: yap is quitting.
pub(crate) fn save_and_close(app: &AppHandle) {
    if let Err(e) = save(app) {
        eprintln!("yap: {e}");
    }
    app.state::<Window>().saver.close();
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

/// The files of yap's Claude Code plugin, as the repository has them, for the build to carry: a Linux
/// release is one binary, with no bundle to put them in.
const PLUGIN_FILES: [(&str, &str); 2] = [
    (".claude-plugin/plugin.json", include_str!("../../../plugin/.claude-plugin/plugin.json")),
    ("skills/yap/SKILL.md", include_str!("../../../plugin/skills/yap/SKILL.md")),
];

/// The folder of yap's Claude Code plugin (ADR 0006): the repository's copy in a dev build, so
/// changes to the skill show at once, else the one bundled with the app on macOS, and on Linux the
/// one the binary carries, written to yap's own temp folder.
fn plugin(app: &AppHandle) -> Option<PathBuf> {
    let dir = if cfg!(debug_assertions) {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugin")
    } else if cfg!(target_os = "macos") {
        app.path().resource_dir().ok()?.join("plugin")
    } else {
        let dir = std::env::temp_dir().join(format!("yap-{}", yap_core::VERSION)).join("plugin");
        // Best effort: without it, Claude in yap only lacks the yap skill.
        write_plugin(&dir)
            .inspect_err(|e| eprintln!("yap: can't write yap's plugin to {}: {e}", dir.display()))
            .ok()?;
        dir
    };
    // Best effort: without it, Claude in yap only lacks the yap skill.
    let dir = dir.canonicalize().inspect_err(|e| eprintln!("yap: can't find yap's plugin: {e}")).ok()?;
    Some(dir)
}

/// Writes the plugin the binary carries into `dir`, over what an earlier start left.
fn write_plugin(dir: &Path) -> std::io::Result<()> {
    for (path, contents) in PLUGIN_FILES {
        let file = dir.join(path);
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(file, contents)?;
    }
    Ok(())
}

/// The Layout the Workspace had when it was last open, or `null` when nothing's saved.
#[tauri::command]
fn saved_layout(window: State<'_, Window>) -> Option<Node> {
    window.layout.clone()
}

/// Takes the Layout as it is now, to be saved.
#[tauri::command]
fn save_layout(window: State<'_, Window>, layout: Node) -> Result<(), String> {
    window.saver.set_layout(layout).map_err(|e| e.to_string())
}

/// Zooms the window `steps` steps in (out, when negative), or back to the Settings' zoom when 0.
#[tauri::command]
fn zoom(app: AppHandle, window: State<'_, Window>, steps: i32) {
    let zoom = (steps != 0).then(|| step_zoom(window.zoom(), steps));
    window.set_zoom(zoom);
    apply_zoom(&app);
}

/// Opens your settings file in the system's default text editor, creating it first if needed.
#[tauri::command]
async fn edit_settings() -> Result<(), String> {
    let file = settings_file(cfg!(debug_assertions), |key| std::env::var(key).ok()).ok_or("HOME isn't set")?;
    let error = |e: std::io::Error| format!("can't open {}: {e}", file.display());
    create_settings(&file).map_err(error)?;
    let default_app = default_text_app();
    for words in yap_core::text_editor_commands(&file, default_app.as_deref()) {
        let [program, args @ ..] = words.as_slice() else { continue };
        if std::process::Command::new(program).args(args).status().is_ok_and(|status| status.success()) {
            return Ok(());
        }
    }
    Err(format!("no text editor opened {}", file.display()))
}

/// The desktop entry of the default app for `text/plain`, which Linux asks `xdg-mime`; macOS has no use for it.
fn default_text_app() -> Option<String> {
    if cfg!(target_os = "macos") {
        return None;
    }
    let out = std::process::Command::new("xdg-mime").args(["query", "default", "text/plain"]).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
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
