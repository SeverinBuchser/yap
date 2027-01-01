//! What the CLI asks of the windows (ADR 0005): the endpoint's `App`, which hands each page the Cards
//! to show, the Tauri commands that answer an Agent waiting for a Reply (issue #6), and those a
//! Plugin's Card calls through its page (issue #14).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::AppHandle;
use tauri::State;
use tauri::ipc::Channel;

use yap_core::server::{App, PluginCard, Show, Wait};
use yap_core::update::Version;
use yap_core::{OpenWorkspace, PluginHost, Plugins, Reference, Reply, ReplyWait, Waits, WindowId, Windows};

use crate::terminals::Sessions;
use crate::update::UpdateInfo;
use crate::windows::{self, Win};

/// What the page is asked to show: a Card for the CLI, or something to tell you.
#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Request {
    File {
        root: String,
        path: String,
        opener: Option<Opener>,
        wait: Option<WaitInfo>,
        /// You opened it yourself, from the File menu: it takes Focus, as a command's Card does only
        /// when the command waits (ADR 0018).
        yours: bool,
    },
    Terminal {
        run: Option<String>,
        opener: Option<Opener>,
        /// What `open_session` takes for a Plugin's Backend to hear when `run` ends (ADR 0021).
        hears: Option<u64>,
    },
    /// A Plugin's Card, with the page to load into its sandboxed iframe and what its `open` gets.
    Plugin(PluginCardInfo),
    /// The settings of the Plugin of Card `id` changed (ADR 0020): its Frontend's `settings` hears
    /// them.
    PluginSettings { id: u64, values: serde_json::Value },
    /// A message for the Frontend of the Plugin's Card `id`: from the command that opened it, or
    /// from its Backend.
    PluginMessage { id: u64, message: serde_json::Value },
    /// Close the Plugin's Card `id`: the command that opened it has gone, or its Backend ended it.
    PluginClose { id: u64 },
    /// ⌘W from the menu (#33): close what ⌘W closes in the page.
    CloseCard,
    /// The Backend of the Plugin's Card `id` failed: the Card shows `why` until you close it.
    PluginFailed { id: u64, why: String },
    /// Something you should know, shown until you dismiss it.
    Notice { text: String },
    /// The Workspace or the Settings changed.
    Workspace,
    /// Where self-update stands (ADR 0010), for the notice at the foot of the window.
    Update {
        #[serde(flatten)]
        info: UpdateInfo,
    },
    /// Restarting would stop `text`'s Terminals: ask first.
    ConfirmRestart { text: String },
}

/// The Card a new Card was opened from, which it never covers (ADR 0018): `{ "terminal": 4 }` or
/// `{ "plugin": 7 }` to the page.
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Opener {
    /// The Terminal a command ran in (`YAP_TERMINAL`).
    Terminal(u32),
    /// The Plugin's Card whose Backend asked for it.
    Plugin(u64),
}

/// A Plugin's Card, as the page makes it.
#[derive(Clone, Serialize)]
pub(crate) struct PluginCardInfo {
    id: u64,
    name: String,
    /// The page to load into its sandboxed iframe.
    page: String,
    /// What its `open` gets.
    input: serde_json::Value,
    /// Whether it's saved with the Layout, and comes back with it.
    comes_back: bool,
    /// Whether it has yap's prompt bar under it (ADR 0016).
    prompt_bar: bool,
    /// The command waiting for your Reply in its reply bar, if one does.
    wait: Option<WaitInfo>,
    /// The Card it was opened from.
    opener: Option<Opener>,
    /// Whether a command waits on it (`--wait`).
    waited: bool,
    /// Its Plugin's settings, which its `settings` gets before `open`; none when it declares none.
    settings: Option<serde_json::Value>,
}

impl From<PluginCard> for PluginCardInfo {
    fn from(card: PluginCard) -> Self {
        Self {
            id: card.id,
            name: card.name,
            page: card.page,
            input: card.input,
            comes_back: card.comes_back,
            prompt_bar: card.prompt_bar,
            wait: card.wait.map(WaitInfo::from),
            opener: card.opener.map(Opener::Terminal),
            waited: card.waited,
            // Filled in by whoever knows the Card's window.
            settings: None,
        }
    }
}

/// An Agent waiting on a Card, as the page shows it in the reply bar.
#[derive(Clone, Serialize)]
pub(crate) struct WaitInfo {
    id: u64,
    terminal: Option<u32>,
    message: String,
}

impl From<Wait> for WaitInfo {
    fn from(w: Wait) -> Self {
        Self { id: w.id, terminal: w.terminal, message: w.message }
    }
}

/// What the page is asked to show for `card`, opened from `opener`, with `wait`; `yours` when you
/// opened it yourself.
fn request_for(card: Show, opener: Option<Opener>, wait: Option<WaitInfo>, yours: bool) -> Request {
    match card {
        Show::File { root, path } => {
            Request::File { root: root.to_string_lossy().into_owned(), path, opener, wait, yours }
        }
        // No root names a file outside the Workspace (#24).
        Show::Outside { path } => {
            Request::File { root: String::new(), path: path.to_string_lossy().into_owned(), opener, wait, yours }
        }
        Show::Terminal { run } => Request::Terminal { run, opener, hears: None },
    }
}

/// Where a window's requests go: held until its page listens, then straight to it.
enum Page {
    Loading(Vec<Request>),
    Listening(Channel<Request>),
}

/// The windows, as the endpoint sees them.
pub(crate) struct Remote {
    app: AppHandle,
    windows: Arc<Windows>,
    sessions: Arc<Sessions>,
    plugins: Arc<Plugins>,
    pages: Mutex<HashMap<WindowId, Page>>,
}

impl Remote {
    pub(crate) fn new(app: AppHandle, windows: Arc<Windows>, sessions: Arc<Sessions>, plugins: Arc<Plugins>) -> Self {
        Self { app, windows, sessions, plugins, pages: Mutex::default() }
    }

    /// Window `id` is there, its page not yet loaded.
    pub(crate) fn add_window(&self, id: WindowId) {
        self.pages().insert(id, Page::Loading(Vec::new()));
    }

    /// Window `id` is gone. Its Plugins' Cards went with it: their commands hear that you closed them,
    /// or that yap is quitting.
    pub(crate) fn remove_window(&self, id: WindowId) {
        self.pages().remove(&id);
        self.plugins.window_gone(id, self.windows.is_quitting());
    }

    /// Tells you `text` in window `id`.
    pub(crate) fn notice(&self, id: WindowId, text: String) {
        self.send(id, Request::Notice { text });
    }

    /// ⌘W, which the macOS menu takes, for window `id`'s page (#33).
    pub(crate) fn close_card(&self, id: WindowId) {
        self.send(id, Request::CloseCard);
    }

    /// Shows `card`, which you picked in the File menu, in window `id`.
    pub(crate) fn show_yours(&self, id: WindowId, card: Show) {
        self.send(id, request_for(card, None, None, true));
    }

    /// Tells you `text` in the window used last, or on stderr when none is open.
    pub(crate) fn notice_front(&self, text: String) {
        match self.windows.front() {
            Some(id) => self.notice(id, text),
            None => eprintln!("yap: {text}"),
        }
    }

    /// Makes window `id`'s page read the Workspace and the Settings again.
    pub(crate) fn workspace_changed(&self, id: WindowId) {
        self.send(id, Request::Workspace);
    }

    /// Tells the Plugins' Cards of window `id` their settings, where they changed in `open`, its
    /// Workspace (ADR 0020): their Backends, and their pages.
    pub(crate) fn settings_changed(&self, id: WindowId, open: &OpenWorkspace) {
        for (card, values) in self.plugins.tell_all_settings(id, open) {
            self.send(id, Request::PluginSettings { id: card, values });
        }
    }

    /// Has the Settings Card of `open` show the installed Plugins' settings.
    pub(crate) fn use_plugins(&self, open: &OpenWorkspace) {
        open.use_plugins(Arc::clone(&self.plugins));
    }

    /// Tells every page where self-update stands.
    pub(crate) fn update(&self, info: UpdateInfo) {
        for id in self.windows.ids() {
            self.send(id, Request::Update { info: info.clone() });
        }
    }

    /// Asks you, in the window used last, whether to restart although `text` would stop.
    pub(crate) fn confirm_restart(&self, text: String) {
        let Some(id) = self.windows.front() else { return };
        self.focus(id);
        self.send(id, Request::ConfirmRestart { text });
    }

    fn send(&self, id: WindowId, request: Request) {
        let mut pages = self.pages();
        match pages.get_mut(&id) {
            Some(Page::Loading(held)) => held.push(request),
            Some(Page::Listening(channel)) => {
                // Best effort: the page is gone only while the app is quitting.
                let _ = channel.send(request);
            }
            // The window closed.
            None => {}
        }
    }

    fn pages(&self) -> std::sync::MutexGuard<'_, HashMap<WindowId, Page>> {
        self.pages.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl App for Remote {
    fn windows(&self) -> &Windows {
        &self.windows
    }

    fn terminal_window(&self, terminal: u32) -> Option<WindowId> {
        self.sessions.window(terminal)
    }

    fn home(&self) -> Option<std::path::PathBuf> {
        std::env::var_os("HOME").map(std::path::PathBuf::from)
    }

    fn open_window(&self, window: WindowId) {
        // Best effort: it is said in the window used last, and the CLI has nothing to add.
        let _ = windows::create(&self.app, window).inspect_err(|e| self.notice_front(e.clone()));
    }

    fn show(&self, window: WindowId, card: Show, opener: Option<u32>, wait: Option<Wait>) {
        self.send(window, request_for(card, opener.map(Opener::Terminal), wait.map(WaitInfo::from), false));
    }

    fn focus(&self, window: WindowId) {
        windows::focus(&self.app, window);
    }

    fn plugins(&self) -> &Plugins {
        &self.plugins
    }

    fn open_plugin(&self, window: WindowId, card: PluginCard) {
        let settings = self.windows.get(window).and_then(|open| self.plugins.tell_settings(window, card.id, &open));
        self.send(window, Request::Plugin(PluginCardInfo { settings, ..card.into() }));
    }

    fn plugin_message(&self, id: u64, message: serde_json::Value) {
        let window = self.plugins.window_of(id);
        if let Some(window) = window {
            self.send(window, Request::PluginMessage { id, message });
        }
    }

    fn close_plugin(&self, id: u64) {
        let window = self.plugins.forget(id);
        if let Some(window) = window {
            self.send(window, Request::PluginClose { id });
        }
    }

    fn waiting(&self, terminal: u32, message: &str) -> Option<ReplyWait> {
        Some(self.sessions.get(terminal).ok()?.wait_for_reply(message))
    }

    fn update_installed(&self, version: Version) {
        crate::update::installed(&self.app, version);
    }
}

impl PluginHost for Remote {
    fn to_frontend(&self, window: WindowId, id: u64, message: serde_json::Value) {
        self.send(window, Request::PluginMessage { id, message });
    }

    fn end_card(&self, window: WindowId, id: u64) {
        self.send(window, Request::PluginClose { id });
    }

    fn backend_failed(&self, window: WindowId, id: u64, why: String) {
        self.send(window, Request::PluginFailed { id, why });
    }

    fn open_terminal(&self, window: WindowId, id: u64, run: String, hears: Option<u64>) {
        self.send(window, Request::Terminal { run: Some(run), opener: Some(Opener::Plugin(id)), hears });
    }
}

/// Starts handing the page what the CLI asks for, the requests that came while it loaded first.
#[tauri::command]
pub(crate) fn listen_remote(window: Win, remote: State<'_, Arc<Remote>>, requests: Channel<Request>) {
    let mut pages = remote.pages();
    if let Some(Page::Loading(held)) = pages.get_mut(&window.id) {
        for request in held.drain(..) {
            // Best effort: the page is gone only while the app is quitting.
            let _ = requests.send(request);
        }
    }
    pages.insert(window.id, Page::Listening(requests));
}

/// Answers wait `id` with your Reply: Done when there's no `text` and no `references`.
#[tauri::command]
pub(crate) fn reply_wait(
    waits: State<'_, Arc<Waits>>,
    id: u64,
    text: Option<String>,
    references: Vec<Reference>,
) -> Result<(), String> {
    waits.reply(id, Reply::new(text, references)).map_err(|e| e.to_string())
}

/// Ends wait `id`: you closed its Card without replying.
#[tauri::command]
pub(crate) fn close_wait(waits: State<'_, Arc<Waits>>, id: u64) {
    // Already ended is fine: the Card closes either way.
    let _ = waits.close(id);
}

/// Tells you `body` under `title` as a system notification, when an Agent is done or blocked and
/// you can't see its Terminal (#7). The page decides when, since only it knows what's on screen.
#[tauri::command]
pub(crate) fn notify(app: AppHandle, title: String, body: String) {
    use tauri_plugin_notification::NotificationExt;
    // Best effort: notifications the user turned off for yap don't stop anything.
    let _ = app.notification().builder().title(title).body(body).show();
}

/// A Plugin's `send(message)`: tells the command waiting on its Card. Fails when none waits, which
/// the page ignores.
#[tauri::command]
pub(crate) fn plugin_send(plugins: State<'_, Arc<Plugins>>, id: u64, message: serde_json::Value) -> Result<(), String> {
    plugins.send(id, message).map_err(|e| e.to_string())
}

/// A Plugin's `respond(response)`: the command waiting on its Card prints it. The page closes the Card.
#[tauri::command]
pub(crate) fn plugin_respond(plugins: State<'_, Arc<Plugins>>, id: u64, response: serde_json::Value) {
    // With no command waiting there's no one to tell; the Card closes either way.
    let _ = plugins.respond(id, response);
}

/// You closed the Plugin's Card `id`: the command waiting on it hears so.
#[tauri::command]
pub(crate) fn plugin_close(plugins: State<'_, Arc<Plugins>>, id: u64) {
    // Already ended is fine: the Card closes either way.
    let _ = plugins.close(id);
}

/// The Frontend of the Plugin's Card `id` has loaded: its Backend, if it has one, starts, hearing
/// the window's Workspace after its input (ADR 0016).
#[tauri::command]
pub(crate) fn plugin_ready(window: Win, plugins: State<'_, Arc<Plugins>>, remote: State<'_, Arc<Remote>>, id: u64) {
    plugins.tell_workspace(window.id, id, &window.workspace());
    // Only when they changed since the Card opened, which told the page what they were.
    if let Some(values) = plugins.tell_settings(window.id, id, &window.open) {
        remote.send(window.id, Request::PluginSettings { id, values });
    }
    plugins.card_ready(id);
}

/// You used an Action that reuses the Plugin's Card `id` (ADR 0017): its Backend reads `input` as
/// `{"from":"action"}`. Without a Backend, `input` comes back, for the Frontend's `open`.
#[tauri::command]
pub(crate) fn plugin_action(
    plugins: State<'_, Arc<Plugins>>,
    id: u64,
    input: serde_json::Value,
) -> Result<Option<serde_json::Value>, String> {
    plugins.action(id, input).map_err(|e| e.to_string())
}

/// The window's Workspace changed: the Backend of its Plugin's Card `id` hears it, if it changed
/// since it last heard (ADR 0016).
#[tauri::command]
pub(crate) fn plugin_workspace(window: Win, plugins: State<'_, Arc<Plugins>>, id: u64) {
    plugins.tell_workspace(window.id, id, &window.workspace());
}

/// A Plugin the Search and ⌘P offer (#30), with the Actions it adds to other Cards (ADR 0017).
#[derive(Serialize)]
pub(crate) struct PluginInfo {
    name: String,
    builtin: bool,
    actions: Vec<yap_core::Action>,
}

/// The Plugins that can be opened, for the Search, ⌘P and the Actions on Cards: those that can't are
/// left out, and `yap plugin list` says why.
#[tauri::command]
pub(crate) fn plugin_list(plugins: State<'_, Arc<Plugins>>) -> Vec<PluginInfo> {
    let listed = plugins.list().into_iter().filter(|p| p.problem.is_none());
    listed.map(|p| PluginInfo { name: p.name, builtin: p.builtin, actions: p.actions }).collect()
}

/// Opens a Card of Plugin `name` in this window, as the Search and ⌘P do (#30), or as a saved Layout
/// brings it back (#31), with `input` (`null` from the Search). No command waits on it.
#[tauri::command]
pub(crate) fn open_plugin_card(
    window: Win,
    plugins: State<'_, Arc<Plugins>>,
    name: String,
    input: serde_json::Value,
) -> Result<PluginCardInfo, String> {
    let plugin = plugins.load(&name).map_err(|e| e.to_string())?;
    let (id, _) = plugins.open_card(window.id, false, &plugin, input.clone());
    let card = PluginCard {
        id,
        name: plugin.name.clone(),
        page: plugin.page(),
        input,
        comes_back: plugin.comes_back(),
        prompt_bar: plugin.has_prompt_bar(),
        wait: None,
        // The page knows the Card it opened it from.
        opener: None,
        waited: false,
    };
    let settings = plugins.tell_settings(window.id, id, &window.open);
    Ok(PluginCardInfo { settings, ..card.into() })
}
