//! The app: the windows, one per Workspace, and the CLI's endpoint (ADR 0004, ADR 0005, #20). The
//! Tauri commands the page calls are in `files` (files and the History), `terminals` (Sessions) and
//! `remote` (what the CLI asked for); `windows` makes the windows.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager, RunEvent, WindowEvent};

use yap_core::server::Server;
use yap_core::{
    Appearance, Builtins, Frame, Node, OpenError, Opened, Plugins, ProblemLog, SettingsScope, ShellIntegration, Store,
    Theme, Waits, WindowId, Windows, create_settings, data_folder, settings_file, step_zoom,
};

use crate::files;
use crate::menu;
use crate::remote::{self, Remote};
use crate::settings;
use crate::terminals::{self, Launch, Sessions};
use crate::update::{self, SelfUpdate};
use crate::windows::{self, Registry, Win};

/// How often yap saves what changed in each window.
const SAVE_INTERVAL: Duration = Duration::from_millis(500);

/// What starts the app: a folder or Workspace file (just that Workspace, #20), or the Dock, Finder or
/// a launcher (every window that was open, else the one closed last, else home).
enum Start {
    Workspace(PathBuf),
    /// As the Dock does: the windows open when yap quit.
    Windows,
}

/// The folder a start with no path opens: the one yap was started from, unless Finder or the Dock
/// started it (in `/`), or `last`, a desktop launcher, asked for the Workspaces open last (#20).
pub(crate) fn launch_folder(last: bool) -> Option<PathBuf> {
    std::env::current_dir().ok().filter(|dir| dir.parent().is_some() && !last)
}

/// Starts the app and blocks until it quits. `folder` is what a command opened it with (see
/// `launch_folder`); without one every window that was open comes back (#20). Everything comes back
/// as it was saved (#11).
pub(crate) fn run(folder: Option<PathBuf>) {
    let env = |key: &str| std::env::var(key).ok();
    let data = data_folder(cfg!(debug_assertions), env).unwrap_or_else(|| std::env::temp_dir().join("yap"));
    let plugins = Arc::new(Plugins::in_data_folder(&data).with_builtins(Builtins::for_build(cfg!(debug_assertions))));
    let store = Store::new(data.clone());
    let settings = settings_file(cfg!(debug_assertions), |key| std::env::var(key).ok());
    if let Some(folder) = settings.as_deref().and_then(yap_core::themes_folder) {
        // Best effort: edits to your settings file, and new theme files, can only be followed in
        // folders that are there.
        let _ = std::fs::create_dir_all(folder);
    }
    let windows = Arc::new(Windows::new(settings, store.clone()));
    let start = folder.map_or(Start::Windows, Start::Workspace);
    let opened = match first_windows(&windows, start) {
        Ok(opened) if !opened.is_empty() => opened,
        Ok(_) => {
            eprintln!("yap: can't tell which folder to open: HOME isn't set");
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("yap: {e}");
            std::process::exit(1);
        }
    };
    let problems = ProblemLog::in_data_folder(&data);
    let sessions = Arc::new(Sessions::default());
    let waits = Arc::new(Waits::new());
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup({
            let (windows, sessions, waits) = (Arc::clone(&windows), Arc::clone(&sessions), Arc::clone(&waits));
            let plugins = Arc::clone(&plugins);
            move |app| {
                let launch = Launch { integration: integration(), claude_plugin: claude_plugin(app.handle(), &data) };
                app.manage(Arc::new(Registry::new(store, launch)));
                let remote =
                    Arc::new(Remote::new(app.handle().clone(), Arc::clone(&windows), sessions, Arc::clone(&plugins)));
                plugins.set_host(Arc::clone(&remote) as Arc<dyn yap_core::PluginHost>);
                app.manage(Arc::clone(&remote));
                // On Linux each window gets a bar with the File menu (#26), and the update is offered
                // in the window's notice.
                let (menu, update_item) = menu::build(app.handle())?;
                app.set_menu(menu)?;
                app.manage(Arc::new(SelfUpdate::new(update_item, &data)));
                for window in &opened {
                    windows::create(app.handle(), window.id)?;
                }
                serve(remote, waits);
                keep_saving(app.handle().clone());
                update::start_checking(app.handle());
                Ok(())
            }
        })
        .manage(windows)
        .manage(sessions)
        .manage(waits)
        .manage(plugins)
        .manage(problems)
        .on_menu_event(|app, event| menu::clicked(app, event.id().as_ref()))
        .invoke_handler(tauri::generate_handler![
            terminals::open_session,
            terminals::close_session,
            terminals::write_session,
            terminals::resize_session,
            terminals::copy_from_session,
            terminals::session_running,
            terminals::session_dir,
            terminals::send_prompt,
            terminals::cancel_queue,
            terminals::seen_session,
            terminals::locate_paths,
            terminals::reload_environment,
            remote::listen_remote,
            remote::reply_wait,
            remote::close_wait,
            remote::plugin_send,
            remote::plugin_respond,
            remote::plugin_close,
            remote::plugin_ready,
            remote::plugin_workspace,
            remote::plugin_action,
            windows::close_window,
            remote::plugin_list,
            remote::open_plugin_card,
            remote::notify,
            window_workspace,
            saved_layout,
            save_layout,
            zoom,
            edit_settings,
            open_link,
            note_problem,
            settings::settings_view,
            settings::change_setting,
            settings::reset_settings,
            settings::installed_fonts,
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
        ])
        .on_window_event(|window, event| {
            let app = window.app_handle();
            let Some(id) = windows::id_of(window.label()) else { return };
            match event {
                WindowEvent::Moved(_) | WindowEvent::Resized(_) => note_frame(app, id),
                WindowEvent::Focused(true) => {
                    app.state::<Arc<Windows>>().used(id);
                    // The native theme is the app's, not the window's: it follows the window in use.
                    windows::apply_native_theme(app, id);
                }
                WindowEvent::ThemeChanged(theme) => windows::system_changed(app, id, *theme),
                // What's open is what comes back: not what's left once Terminals end.
                WindowEvent::CloseRequested { .. } => save_and_close(app, id),
                WindowEvent::Destroyed => windows::closed(app, id),
                _ => {}
            }
        })
        .build(tauri::generate_context!());
    match result {
        Ok(app) => app.run(|app, event| match event {
            RunEvent::ExitRequested { api, code, .. } => {
                // Closing the last window quits yap on Linux; on macOS it stays, its endpoint
                // answering, until ⌘Q (#20).
                if code.is_none() && cfg!(target_os = "macos") {
                    api.prevent_exit();
                } else {
                    save_and_close_all(app);
                }
            }
            RunEvent::Exit => save_and_close_all(app),
            // A click on the Dock icon with no window open.
            #[cfg(target_os = "macos")]
            RunEvent::Reopen { has_visible_windows, .. } => reopen(app, has_visible_windows),
            _ => {}
        }),
        Err(e) => {
            eprintln!("yap: can't start the app: {e}");
            std::process::exit(1);
        }
    }
}

/// The windows yap starts with, for `start`.
fn first_windows(windows: &Windows, start: Start) -> Result<Vec<Opened>, OpenError> {
    match start {
        Start::Workspace(path) => windows.open(&path).map(|opened| vec![opened]),
        Start::Windows => Ok(windows.restore(std::env::var_os("HOME").map(PathBuf::from).as_deref())),
    }
}

/// The Dock icon was clicked: with no window open, the Workspace whose window closed last opens, else
/// your home folder; minimized windows come back.
#[cfg(target_os = "macos")]
fn reopen(app: &AppHandle, has_visible_windows: bool) {
    let windows = app.state::<Arc<Windows>>();
    if let Some(front) = windows.front() {
        if !has_visible_windows {
            windows::focus(app, front);
        }
        return;
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match windows.reopen(home.as_deref()) {
        // Best effort: the window not opening is said, and the Dock click has nothing to add.
        Some(opened) => drop(windows::create(app, opened.id).inspect_err(|e| eprintln!("yap: {e}"))),
        None => eprintln!("yap: can't tell which folder to open: HOME isn't set"),
    }
}

/// Keeps window `id` on its Workspace and Settings as they change, and says what's wrong with them.
pub(crate) fn follow(open: &Arc<yap_core::OpenWorkspace>, app: &AppHandle, remote: &Arc<Remote>, id: WindowId) {
    let (app, remote, following) = (app.clone(), Arc::clone(remote), Arc::downgrade(open));
    let before = std::sync::Mutex::new(open.settings().zoom);
    let native = std::sync::Mutex::new(windows::Native::of(open));
    remote.use_plugins(open);
    open.listen(move |notices| {
        for notice in notices {
            remote.notice(id, notice);
        }
        let Some(open) = following.upgrade() else { return };
        let zoom = open.settings().zoom;
        let before = std::mem::replace(&mut *before.lock().unwrap_or_else(|e| e.into_inner()), zoom);
        // A new zoom in the Settings applies over one you chose.
        if zoom != before {
            if let Some(window) = app.state::<Arc<Registry>>().get(id) {
                window.set_zoom(None);
            }
            apply_zoom(&app, id);
        }
        let now = windows::Native::of(&open);
        if std::mem::replace(&mut *native.lock().unwrap_or_else(|e| e.into_inner()), now.clone()) != now {
            windows::apply_native_theme(&app, id);
        }
        remote.workspace_changed(id);
        remote.settings_changed(id, &open);
    });
}

/// Remembers where window `id` is. Best effort: it comes back where it was before.
fn note_frame(app: &AppHandle, id: WindowId) {
    let (Some(state), Some(window)) =
        (app.state::<Arc<Registry>>().get(id), app.get_webview_window(&windows::label(id)))
    else {
        return;
    };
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

/// Saves each window's state whenever it changed, on a thread of its own.
fn keep_saving(app: AppHandle) {
    std::thread::spawn(move || {
        // Said once per window, not at every try.
        let mut said: std::collections::HashMap<WindowId, String> = std::collections::HashMap::new();
        loop {
            std::thread::sleep(SAVE_INTERVAL);
            for window in app.state::<Arc<Registry>>().all() {
                let failed = save(&app, &window).err();
                if failed.as_ref() != said.get(&window.id) {
                    failed.iter().for_each(|e| eprintln!("yap: {e}"));
                    match failed {
                        Some(e) => said.insert(window.id, e),
                        None => said.remove(&window.id),
                    };
                }
            }
        }
    });
}

fn save(app: &AppHandle, window: &windows::Window) -> Result<(), String> {
    // A window without a Workspace isn't saved or restored (#24).
    if window.open.is_empty() {
        return Ok(());
    }
    let sessions = app.state::<Arc<Sessions>>();
    let terminal = |id| sessions.get(id).ok().map(|session| session.restore_point());
    window.saver.save(&window.open.identity(), terminal).map_err(|e| e.to_string())
}

/// Saves window `id`'s state for the last time: it's closing, or yap is quitting.
fn save_and_close(app: &AppHandle, id: WindowId) {
    let Some(window) = app.state::<Arc<Registry>>().get(id) else { return };
    if let Err(e) = save(app, &window) {
        eprintln!("yap: {e}");
    }
    window.saver.close();
}

/// Saves every window's state for the last time: yap is quitting, and every window comes back.
pub(crate) fn save_and_close_all(app: &AppHandle) {
    app.state::<Arc<Windows>>().quit();
    // Before yap's process ends, or the Backends would outlive it (ADR 0013).
    app.state::<Arc<Plugins>>().quit();
    for window in app.state::<Arc<Registry>>().all() {
        save_and_close(app, window.id);
    }
}

/// Draws window `id` at its zoom.
pub(crate) fn apply_zoom(app: &AppHandle, id: WindowId) {
    let (Some(webview), Some(window)) =
        (app.get_webview_window(&windows::label(id)), app.state::<Arc<Registry>>().get(id))
    else {
        return;
    };
    // Best effort: the window stays as it was.
    let _ = webview.set_zoom(window.zoom() / 100.0).inspect_err(|e| eprintln!("yap: can't zoom: {e}"));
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
const CLAUDE_PLUGIN_FILES: [(&str, &str); 5] = [
    (".claude-plugin/plugin.json", include_str!("../../../claude-plugin/.claude-plugin/plugin.json")),
    ("skills/yap/SKILL.md", include_str!("../../../claude-plugin/skills/yap/SKILL.md")),
    ("hooks/hooks.json", include_str!("../../../claude-plugin/hooks/hooks.json")),
    ("hooks/register.tsx", include_str!("../../../claude-plugin/hooks/register.tsx")),
    ("types/index.d.ts", include_str!("../../../claude-plugin/types/index.d.ts")),
];

/// The folder of yap's Claude Code plugin (ADR 0006): the repository's copy in a dev build, so
/// changes to the skill show at once, else the one bundled with the app on macOS, and on Linux the
/// one the binary carries, written to `data`, yap's own folder: the temp folder is shared, where
/// another user could plant a plugin for Claude to load.
fn claude_plugin(app: &AppHandle, data: &Path) -> Option<PathBuf> {
    let dir = if cfg!(debug_assertions) {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../claude-plugin")
    } else if cfg!(target_os = "macos") {
        app.path().resource_dir().ok()?.join("claude-plugin")
    } else {
        let dir = data.join(format!("claude-plugin-{}", yap_core::VERSION));
        // Best effort: without it, Claude in yap only lacks the yap skill.
        write_claude_plugin(&dir)
            .inspect_err(|e| eprintln!("yap: can't write yap's Claude Code plugin to {}: {e}", dir.display()))
            .ok()?;
        dir
    };
    // Best effort: without it, Claude in yap only lacks the yap skill.
    let dir = dir.canonicalize().inspect_err(|e| eprintln!("yap: can't find yap's Claude Code plugin: {e}")).ok()?;
    Some(dir)
}

/// Writes the Claude Code plugin the binary carries into `dir`, over what an earlier start left.
fn write_claude_plugin(dir: &Path) -> std::io::Result<()> {
    for (path, contents) in CLAUDE_PLUGIN_FILES {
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
fn saved_layout(window: Win) -> Option<Node> {
    window.layout.clone()
}

/// Takes the Layout as it is now, to be saved.
#[tauri::command]
fn save_layout(window: Win, layout: Node) -> Result<(), String> {
    window.saver.set_layout(layout).map_err(|e| e.to_string())
}

/// Zooms the window `steps` steps in (out, when negative), or back to the Settings' zoom when 0.
#[tauri::command]
fn zoom(app: AppHandle, window: Win, steps: i32) {
    let zoom = (steps != 0).then(|| step_zoom(window.zoom(), steps));
    window.set_zoom(zoom);
    apply_zoom(&app, window.id);
}

/// Opens your settings file, or with `scope` the window's Workspace file, in the system's default text
/// editor, creating your settings file first if needed.
#[tauri::command]
async fn edit_settings(window: Win, scope: Option<SettingsScope>) -> Result<(), String> {
    let scope = scope.unwrap_or(SettingsScope::You);
    let file = window.open.scope_file(scope).map_err(|e| e.to_string())?;
    if scope == SettingsScope::You {
        create_settings(&file).map_err(|e| format!("can't open {}: {e}", file.display()))?;
    }
    let default_app = default_text_app();
    for words in yap_core::text_editor_commands(&file, default_app.as_deref()) {
        let [program, args @ ..] = words.as_slice() else { continue };
        if std::process::Command::new(program).args(args).status().is_ok_and(|status| status.success()) {
            return Ok(());
        }
    }
    Err(format!("no text editor opened {}", file.display()))
}

/// Opens `link`, a link to the web, in the default browser.
#[tauri::command]
async fn open_link(link: String) -> Result<(), String> {
    let [program, link] = yap_core::browser_command(&link).map_err(|e| e.to_string())?;
    match std::process::Command::new(program).arg(&link).status() {
        Ok(status) if status.success() => Ok(()),
        _ => Err(format!("no browser opened {}", link.display())),
    }
}

/// Logs `problem`, which only the page could see (#46). Best effort: the page can do nothing about a
/// log that can't be written.
#[tauri::command]
async fn note_problem(problems: tauri::State<'_, ProblemLog>, problem: String) -> Result<(), String> {
    let _ = problems.note(&problem).inspect_err(|e| eprintln!("yap: can't log a problem: {e}"));
    Ok(())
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
    /// Your home folder, which a file outside the Workspace is named from.
    home: Option<String>,
    /// Whether the window has no Workspace (#24).
    empty: bool,
    name: String,
    /// The Agent a Prompt starts at a shell's prompt.
    agent: String,
    font: FontInfo,
    /// The window's zoom, in percent.
    zoom: f64,
    theme: ThemeInfo,
    places: Vec<PlaceInfo>,
    scopes: Vec<ScopeInfo>,
}

/// The Theme the window wears: its colours by name, and as the CSS variables the page sets (ADR 0009).
#[derive(Serialize)]
struct ThemeInfo {
    name: String,
    appearance: Appearance,
    colors: BTreeMap<String, String>,
    variables: BTreeMap<String, String>,
}

impl From<Theme> for ThemeInfo {
    fn from(theme: Theme) -> Self {
        let variables = theme.variables().into_iter().collect();
        Self { name: theme.name, appearance: theme.appearance, colors: theme.colors, variables }
    }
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
pub(crate) async fn window_workspace(window: Win) -> Result<WorkspaceInfo, String> {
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
        home: std::env::var("HOME").ok().filter(|home| !home.is_empty()),
        empty: window.open.is_empty(),
        name: window.open.name(),
        agent: settings.default_agent,
        font: FontInfo { family: settings.font_family, size: settings.font_size },
        zoom: window.zoom(),
        theme: window.open.theme().into(),
        places: infos.collect(),
        scopes: scopes.map(|s| ScopeInfo { name: s.name, roots: s.roots.iter().map(|r| text(r)).collect() }).collect(),
    })
}
