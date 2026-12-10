//! What the CLI asks of the windows (ADR 0005): the endpoint's `App`, which hands each page the Cards
//! to show, and the Tauri commands that answer an Agent waiting for a Reply (issue #6).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::AppHandle;
use tauri::State;
use tauri::ipc::Channel;

use yap_core::server::{App, Show, Wait};
use yap_core::update::Version;
use yap_core::{Reference, Reply, ReplyWait, Waits, WindowId, Windows};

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
        wait: Option<WaitInfo>,
    },
    History {
        root: String,
        path: Option<String>,
        commit: Option<String>,
        wait: Option<WaitInfo>,
    },
    Terminal {
        run: Option<String>,
    },
    /// Something you should know, shown until you dismiss it.
    Notice {
        text: String,
    },
    /// The Workspace or the Settings changed.
    Workspace,
    /// Where self-update stands (ADR 0010), for the notice at the foot of the window.
    Update {
        #[serde(flatten)]
        info: UpdateInfo,
    },
    /// Restarting would stop `text`'s Terminals: ask first.
    ConfirmRestart {
        text: String,
    },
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
    pages: Mutex<HashMap<WindowId, Page>>,
}

impl Remote {
    pub(crate) fn new(app: AppHandle, windows: Arc<Windows>, sessions: Arc<Sessions>) -> Self {
        Self { app, windows, sessions, pages: Mutex::default() }
    }

    /// Window `id` is there, its page not yet loaded.
    pub(crate) fn add_window(&self, id: WindowId) {
        self.pages().insert(id, Page::Loading(Vec::new()));
    }

    /// Window `id` is gone.
    pub(crate) fn remove_window(&self, id: WindowId) {
        self.pages().remove(&id);
    }

    /// Tells you `text` in window `id`.
    pub(crate) fn notice(&self, id: WindowId, text: String) {
        self.send(id, Request::Notice { text });
    }

    /// Tells you `text` in the window used last, or on stderr when none is open.
    pub(crate) fn notice_front(&self, text: String) {
        match self.windows.ids().first() {
            Some(id) => self.notice(*id, text),
            None => eprintln!("yap: {text}"),
        }
    }

    /// Makes window `id`'s page read the Workspace and the Settings again.
    pub(crate) fn workspace_changed(&self, id: WindowId) {
        self.send(id, Request::Workspace);
    }

    /// Tells every page where self-update stands.
    pub(crate) fn update(&self, info: UpdateInfo) {
        for id in self.windows.ids() {
            self.send(id, Request::Update { info: info.clone() });
        }
    }

    /// Asks you, in the window used last, whether to restart although `text` would stop.
    pub(crate) fn confirm_restart(&self, text: String) {
        let Some(id) = self.windows.ids().first().copied() else { return };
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

    fn show(&self, window: WindowId, card: Show, wait: Option<Wait>) {
        let wait = wait.map(WaitInfo::from);
        self.send(
            window,
            match card {
                Show::File { root, path } => Request::File { root: root.to_string_lossy().into_owned(), path, wait },
                // No root names a file outside the Workspace (#24).
                Show::Outside { path } => {
                    Request::File { root: String::new(), path: path.to_string_lossy().into_owned(), wait }
                }
                Show::History { root, path, commit } => {
                    Request::History { root: root.to_string_lossy().into_owned(), path, commit, wait }
                }
                Show::Terminal { run } => Request::Terminal { run },
            },
        );
    }

    fn focus(&self, window: WindowId) {
        windows::focus(&self.app, window);
    }

    fn waiting(&self, terminal: u32, message: &str) -> Option<ReplyWait> {
        Some(self.sessions.get(terminal).ok()?.wait_for_reply(message))
    }

    fn update_installed(&self, version: Version) {
        crate::update::installed(&self.app, version);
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
