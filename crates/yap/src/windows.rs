//! The windows on screen (#20): one webview for each window `yap_core::Windows` has open, with the
//! state it keeps of its own (its Layout, zoom and saved frame), and the dialog that opens another.
//! Which window a command acts on is decided in the core; this makes and finds the webviews.

use std::collections::HashMap;
use std::ops::Deref;
use std::path::Path;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};

use tauri::ipc::{CommandArg, CommandItem, InvokeError};
use tauri::window::Color;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, Runtime, WebviewWindow, WebviewWindowBuilder};

use yap_core::server::{self, App};
use yap_core::{
    Appearance, Frame, Node, OpenWorkspace, Saved, Saver, Store, WindowId, Windows, Workspace, WorkspaceFileError,
    is_workspace_file,
};

use crate::files::Watched;
use crate::remote::Remote;
use crate::terminals::{Launch, Sessions};

/// How far a window with no saved place sits from the one before it, in points.
const CASCADE: f64 = 28.0;

/// One window's Workspace, and what it keeps of its own.
pub(crate) struct Window {
    pub(crate) id: WindowId,
    pub(crate) open: Arc<OpenWorkspace>,
    pub(crate) launch: Arc<Launch>,
    /// The zoom you chose with ⌘+ and ⌘−, in percent, until ⌘0 goes back to the Settings'.
    zoom: Mutex<Option<f64>>,
    /// The Layout to restore.
    pub(crate) layout: Option<Node>,
    pub(crate) saver: Saver,
    /// The files its Viewers show.
    pub(crate) watched: Arc<Watched>,
    /// The finds in its Workspace so far: a new one ends the one before.
    pub(crate) finds: Arc<AtomicU64>,
}

impl Window {
    /// The window's Workspace right now.
    pub(crate) fn workspace(&self) -> Arc<Workspace> {
        self.open.workspace()
    }

    /// Zooms to `zoom`, or to the Settings' zoom.
    pub(crate) fn set_zoom(&self, zoom: Option<f64>) {
        *self.zoom.lock().unwrap_or_else(|e| e.into_inner()) = zoom;
        self.saver.set_zoom(zoom);
    }

    /// The window's zoom, in percent.
    pub(crate) fn zoom(&self) -> f64 {
        self.zoom.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or_else(|| self.open.settings().zoom)
    }
}

/// The windows' own state, by window.
pub(crate) struct Registry {
    store: Store,
    launch: Arc<Launch>,
    windows: Mutex<HashMap<WindowId, Arc<Window>>>,
}

impl Registry {
    pub(crate) fn new(store: Store, launch: Launch) -> Self {
        Self { store, launch: Arc::new(launch), windows: Mutex::default() }
    }

    pub(crate) fn get(&self, id: WindowId) -> Option<Arc<Window>> {
        self.windows.lock().unwrap_or_else(|e| e.into_inner()).get(&id).cloned()
    }

    /// Every window, in no order.
    pub(crate) fn all(&self) -> Vec<Arc<Window>> {
        self.windows.lock().unwrap_or_else(|e| e.into_inner()).values().cloned().collect()
    }

    fn remove(&self, id: WindowId) {
        self.windows.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
    }
}

/// The label of window `id`'s webview.
pub(crate) fn label(id: WindowId) -> String {
    format!("w{id}")
}

/// The window a webview `label` belongs to.
pub(crate) fn id_of(label: &str) -> Option<WindowId> {
    label.strip_prefix('w')?.parse().ok().map(WindowId)
}

/// The window a command came from: a Tauri command takes it as an argument.
pub(crate) struct Win(Arc<Window>);

impl Deref for Win {
    type Target = Window;

    fn deref(&self) -> &Window {
        &self.0
    }
}

impl<'de, R: Runtime> CommandArg<'de, R> for Win {
    fn from_command(command: CommandItem<'de, R>) -> Result<Self, InvokeError> {
        let webview = command.message.webview();
        let window = id_of(webview.label()).and_then(|id| webview.state::<Arc<Registry>>().get(id));
        window.map(Win).ok_or_else(|| InvokeError::from("this window is closed"))
    }
}

/// Makes the webview of window `id`, which `Windows` opened: restores its Layout, frame and zoom,
/// and starts following its Workspace.
pub(crate) fn create(app: &AppHandle, id: WindowId) -> Result<(), String> {
    let open = app.state::<Arc<Windows>>().get(id).ok_or("the window is already closed")?;
    let registry = app.state::<Arc<Registry>>();
    // A window without a Workspace has nothing saved (#24).
    let (saved, unreadable) =
        match Some(&open).filter(|open| !open.is_empty()).map(|o| registry.store.load(&o.identity())) {
            None | Some(Ok(None)) => (Saved::default(), None),
            Some(Ok(Some(saved))) => (saved, None),
            Some(Err(e)) => (Saved::default(), Some(e.to_string())),
        };
    let frame = saved.frame;
    let window = Arc::new(Window {
        id,
        open: Arc::clone(&open),
        launch: Arc::clone(&registry.launch),
        zoom: Mutex::new(saved.zoom),
        layout: saved.layout.clone(),
        saver: Saver::new(registry.store.clone(), saved),
        watched: Arc::default(),
        finds: Arc::default(),
    });
    let remote = Arc::clone(&app.state::<Arc<Remote>>());
    remote.add_window(id);
    registry.windows.lock().unwrap_or_else(|e| e.into_inner()).insert(id, window);
    // `window` is the template tauri.conf.json describes, which isn't made at startup (`create`).
    let mut config = app.config().app.windows.first().cloned().ok_or("tauri.conf.json has no window")?;
    config.label = label(id);
    let others: Vec<_> = app.state::<Arc<Windows>>().ids().into_iter().filter(|w| *w != id).collect();
    let built = WebviewWindowBuilder::from_config(app, &config).and_then(WebviewWindowBuilder::build);
    let webview = match built {
        Ok(webview) => webview,
        Err(e) => {
            forget(app, id);
            return Err(format!("can't open a window: {e}"));
        }
    };
    let cascade = others.iter().find_map(|other| app.get_webview_window(&label(*other)));
    apply_native_theme(app, id);
    show_window(&webview, frame, cascade.as_ref());
    crate::app::apply_zoom(app, id);
    crate::app::follow(&open, app, &remote, id);
    if let Some(unreadable) = unreadable {
        remote.notice(id, unreadable);
    }
    Ok(())
}

/// What of the Theme the native window shows: its title bar, scrollbars and menus, and the colour behind
/// the page.
#[derive(Clone, PartialEq)]
pub(crate) struct Native {
    /// Follow the system's appearance, rather than the Theme's.
    follows_system: bool,
    appearance: Appearance,
    canvas: Option<[u8; 4]>,
}

impl Native {
    pub(crate) fn of(open: &OpenWorkspace) -> Self {
        let theme = open.theme();
        Self { follows_system: open.follows_system(), appearance: theme.appearance, canvas: theme.rgba("canvas") }
    }
}

/// Makes the native window wear the Theme's kind (ADR 0011): light or dark, or the system's own when the
/// Theme follows it, and the Theme's canvas behind the page. Tauri sets the native theme for the whole
/// app on macOS and Linux, so this runs for the window that's in use. Best effort: the page is themed
/// all the same.
pub(crate) fn apply_native_theme(app: &AppHandle, id: WindowId) {
    let (Some(window), Some(webview)) = (app.state::<Arc<Registry>>().get(id), app.get_webview_window(&label(id)))
    else {
        return;
    };
    let native = Native::of(&window.open);
    let set = || -> tauri::Result<()> {
        if native.follows_system {
            webview.set_theme(None)?;
            window.open.set_system_appearance(appearance_of(webview.theme()?));
        } else {
            webview.set_theme(Some(match native.appearance {
                Appearance::Light => tauri::Theme::Light,
                Appearance::Dark => tauri::Theme::Dark,
            }))?;
        }
        webview.set_background_color(native.canvas.map(|[r, g, b, a]| Color(r, g, b, a)))
    };
    if let Err(e) = set() {
        eprintln!("yap: can't set the window's theme: {e}");
    }
}

/// The system is now in `theme`'s mode, as window `id` reports.
pub(crate) fn system_changed(app: &AppHandle, id: WindowId, theme: tauri::Theme) {
    let Some(window) = app.state::<Arc<Registry>>().get(id) else { return };
    window.open.set_system_appearance(appearance_of(theme));
}

fn appearance_of(theme: tauri::Theme) -> Appearance {
    match theme {
        tauri::Theme::Light => Appearance::Light,
        _ => Appearance::Dark,
    }
}

/// Window `id` is gone: drops what it kept, and ends its Terminals.
pub(crate) fn closed(app: &AppHandle, id: WindowId) {
    app.state::<Arc<Windows>>().closed(id);
    forget(app, id);
}

fn forget(app: &AppHandle, id: WindowId) {
    app.state::<Arc<Registry>>().remove(id);
    app.state::<Arc<Remote>>().remove_window(id);
    app.state::<Arc<Sessions>>().close_window(id);
}

/// Puts the window where it was, on a screen that's connected, or a little off the `after` window
/// when it has no place yet, and shows it. Best effort: the window stays where the system put it.
fn show_window(window: &WebviewWindow, frame: Option<Frame>, after: Option<&WebviewWindow>) {
    let placed = match (frame, after) {
        (Some(frame), _) => place_window(window, frame),
        (None, Some(after)) => cascade(window, after),
        (None, None) => Ok(()),
    };
    let shown = window.show().and_then(|()| window.set_focus());
    let full = if frame.is_some_and(|f| f.fullscreen) { window.set_fullscreen(true) } else { Ok(()) };
    if let Err(e) = placed.and(shown).and(full) {
        eprintln!("yap: can't restore the window: {e}");
    }
}

fn cascade(window: &WebviewWindow, after: &WebviewWindow) -> tauri::Result<()> {
    let scale = after.scale_factor()?;
    let at = after.outer_position()?.to_logical::<f64>(scale);
    let size = after.inner_size()?.to_logical::<f64>(scale);
    window.set_size(LogicalSize::new(size.width, size.height))?;
    window.set_position(LogicalPosition::new(at.x + CASCADE, at.y + CASCADE))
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

/// Brings window `id` to the front. Best effort: a window that can't be raised is still there.
pub(crate) fn focus(app: &AppHandle, id: WindowId) {
    let Some(window) = app.get_webview_window(&label(id)) else { return };
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

/// Opens `path`, a folder or a Workspace file, in its window: the one that has it open, else the window
/// used last when that has no Workspace (#24), which keeps its Cards, else a new one.
pub(crate) fn open_path(app: &AppHandle, path: &Path) {
    let remote = app.state::<Arc<Remote>>();
    // Best effort: the window not opening is said, and nothing else depends on it.
    match app.state::<Arc<Windows>>().open_replacing_empty(path) {
        Ok(opened) if opened.created => drop(create(app, opened.id).inspect_err(|e| remote.notice_front(e.clone()))),
        Ok(opened) if opened.replaced => drop(adopt(app, opened.id).inspect_err(|e| remote.notice_front(e.clone()))),
        Ok(opened) => focus(app, opened.id),
        Err(e) => remote.notice_front(e.to_string()),
    }
}

/// Window `id` had no Workspace and `Windows` gave it one: the same webview goes on, with the Cards in
/// it (a Viewer of a file outside the Workspace is as good as before, a Terminal keeps its Session),
/// and its Layout, place and zoom are now the Workspace's to save. The page reads the Workspace again.
fn adopt(app: &AppHandle, id: WindowId) -> Result<(), String> {
    let open = app.state::<Arc<Windows>>().get(id).ok_or("the window is already closed")?;
    let registry = app.state::<Arc<Registry>>();
    let before = registry.get(id).ok_or("the window is already closed")?;
    let saved = before.saver.snapshot();
    // What it would write for the empty window is nothing, but it must not write for the Workspace.
    before.saver.close();
    let window = Arc::new(Window {
        id,
        open: Arc::clone(&open),
        launch: Arc::clone(&before.launch),
        zoom: Mutex::new(saved.zoom),
        layout: saved.layout.clone(),
        saver: Saver::new(registry.store.clone(), saved),
        watched: Arc::clone(&before.watched),
        finds: Arc::clone(&before.finds),
    });
    registry.windows.lock().unwrap_or_else(|e| e.into_inner()).insert(id, window);
    let remote = Arc::clone(&app.state::<Arc<Remote>>());
    apply_native_theme(app, id);
    crate::app::apply_zoom(app, id);
    crate::app::follow(&open, app, &remote, id);
    remote.workspace_changed(id);
    Ok(())
}

/// Shows the system's dialog for a folder or a Workspace file (⌘O), and opens what you pick. In a
/// window without a Workspace, the Workspace you pick opens there instead (#24). The dialog runs on
/// a thread of its own, so the window stays alive behind it.
pub(crate) fn open_dialog(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let dialog = rfd::FileDialog::new().set_title("Open a folder or Workspace file");
        // Only macOS's dialog picks a folder or a file: rfd's GTK and portal dialogs pick one or the
        // other, never either. Elsewhere it's a folder, and a Workspace file opens with `yap <file>`.
        #[cfg(target_os = "macos")]
        let picked = dialog.add_filter("Workspace file", &["yap-workspace", "code-workspace"]).pick_file_or_folder();
        #[cfg(not(target_os = "macos"))]
        let picked = dialog.pick_folder();
        if let Some(path) = picked {
            open_path(&app, &path);
        }
    });
}

/// File › Open File… (#26): shows the system's dialog for any file. A Workspace file opens as a
/// Workspace, as ⌘O does; any other file as a Viewer in the window used last, or with none open in a
/// new window without a Workspace, as `yap open` does.
pub(crate) fn open_file_dialog(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let start = front(&app).map(|(_, open)| open.workspace().root().to_path_buf());
        let mut dialog = rfd::FileDialog::new().set_title("Open a file");
        if let Some(root) = start {
            dialog = dialog.set_directory(root);
        }
        let Some(path) = dialog.pick_file() else { return };
        if is_workspace_file(&path) {
            open_path(&app, &path);
            return;
        }
        let remote = app.state::<Arc<Remote>>();
        let Some((id, open)) = front(&app).or_else(|| open_empty(&app)) else {
            return remote.notice_front("can't tell which folder to open: HOME isn't set".to_owned());
        };
        match server::check_open(&path, &open.workspace()) {
            Ok(card) => remote.show(id, card, None),
            Err(e) => remote.notice(id, e),
        }
    });
}

/// File › Save Workspace As… (⇧⌘S, #26): shows the system's save dialog, starting in the Workspace
/// root with `<root>.yap-workspace`, and saves the Workspace of the window used last there. The
/// window then belongs to the new file. The dialog asks before saving over a file.
pub(crate) fn save_as_dialog(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        save_as(&app);
    });
}

/// File › Add Folder to Workspace… (#26): shows the system's dialog for a folder, and adds it to the
/// Workspace file of the window used last. A Workspace without a file is saved as one first: one
/// with several Folders always has one.
pub(crate) fn add_folder_dialog(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let Some((id, open)) = front_with_workspace(&app) else { return };
        if open.file().is_none() && !save_as(&app) {
            return;
        }
        let dialog = rfd::FileDialog::new().set_title("Add a folder to the Workspace");
        let Some(folder) = dialog.set_directory(open.workspace().root()).pick_folder() else { return };
        if let Err(e) = open.add_folder(&folder) {
            app.state::<Arc<Remote>>().notice(id, e.to_string());
        }
    });
}

/// Asks where to save the Workspace of the window used last, and saves it there: whether it did.
fn save_as(app: &AppHandle) -> bool {
    let Some((id, open)) = front_with_workspace(app) else { return false };
    let root = open.workspace().root().to_path_buf();
    let name = root.file_name().map_or_else(|| "Workspace".into(), |name| name.to_string_lossy().into_owned());
    let picked = rfd::FileDialog::new()
        .set_title("Save the Workspace as a Workspace file")
        .set_directory(&root)
        .set_file_name(format!("{name}.yap-workspace"))
        .add_filter("Workspace file", &["yap-workspace", "code-workspace"])
        .save_file();
    let Some(path) = picked else { return false };
    // The dialog asked before saving over a file: that's `yap save --force`.
    match open.save(&path, true) {
        Ok(()) => {
            app.state::<Arc<Windows>>().changed();
            true
        }
        Err(e) => {
            app.state::<Arc<Remote>>().notice(id, e.to_string());
            false
        }
    }
}

/// The window used last, and its Workspace.
fn front(app: &AppHandle) -> Option<(WindowId, Arc<OpenWorkspace>)> {
    let windows = app.state::<Arc<Windows>>();
    let id = windows.front()?;
    Some((id, windows.get(id)?))
}

/// The window used last, if it has a Workspace; one without is told it has nothing to save (#24).
fn front_with_workspace(app: &AppHandle) -> Option<(WindowId, Arc<OpenWorkspace>)> {
    let (id, open) = front(app)?;
    if open.is_empty() {
        app.state::<Arc<Remote>>().notice(id, WorkspaceFileError::NoWorkspace.to_string());
        return None;
    }
    Some((id, open))
}

/// A new window without a Workspace (#24), as `yap open` makes with none open.
fn open_empty(app: &AppHandle) -> Option<(WindowId, Arc<OpenWorkspace>)> {
    let home = std::env::var_os("HOME")?;
    let opened = app.state::<Arc<Windows>>().open_empty(Path::new(&home));
    if opened.created {
        // Best effort: it is said in the window used last.
        let _ = create(app, opened.id).inspect_err(|e| app.state::<Arc<Remote>>().notice_front(e.clone()));
    }
    Some((opened.id, opened.open))
}

/// ⌘W in the macOS menu (#33): the page of the window used last closes what ⌘W closes there.
pub(crate) fn close_card(app: &AppHandle) {
    if let Some(id) = app.state::<Arc<Windows>>().front() {
        app.state::<Arc<Remote>>().close_card(id);
    }
}

/// ⇧⌘W in the macOS menu (#33): closes the window used last. Best effort: one that won't close
/// stays.
pub(crate) fn close_front(app: &AppHandle) {
    let Some(id) = app.state::<Arc<Windows>>().front() else { return };
    if let Some(window) = app.get_webview_window(&label(id)) {
        let _ = window.close();
    }
}

/// The page closes its own window: ⌘W with only a Search left, and ⇧⌘W on Linux (#33).
#[tauri::command]
pub(crate) fn close_window(webview: WebviewWindow) -> Result<(), String> {
    webview.close().map_err(|e| e.to_string())
}
