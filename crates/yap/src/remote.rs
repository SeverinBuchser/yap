//! What the CLI asks of the window (ADR 0005): the endpoint's `App`, which hands the page the Cards
//! to show, and the Tauri commands that answer an Agent waiting for a Reply (issue #6).

use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};

use yap_core::server::{App, Show, Wait};
use yap_core::update::Version;
use yap_core::{OpenWorkspace, Reference, Reply, ReplyWait, Waits};

use crate::terminals::Sessions;
use crate::update::UpdateInfo;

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

/// Where requests go: held until the page listens, then straight to it.
enum Page {
    Loading(Vec<Request>),
    Listening(Channel<Request>),
}

/// The window, as the endpoint sees it.
pub(crate) struct Remote {
    app: AppHandle,
    open: Arc<OpenWorkspace>,
    sessions: Arc<Sessions>,
    page: Mutex<Page>,
}

impl Remote {
    pub(crate) fn new(app: AppHandle, open: Arc<OpenWorkspace>, sessions: Arc<Sessions>) -> Self {
        Self { app, open, sessions, page: Mutex::new(Page::Loading(Vec::new())) }
    }

    /// Tells you `text` in the window.
    pub(crate) fn notice(&self, text: String) {
        self.send(Request::Notice { text });
    }

    /// Makes the page read the Workspace and the Settings again.
    pub(crate) fn workspace_changed(&self) {
        self.send(Request::Workspace);
    }

    /// Tells the page where self-update stands.
    pub(crate) fn update(&self, info: UpdateInfo) {
        self.send(Request::Update { info });
    }

    /// Asks you, in the window, whether to restart although `text` would stop.
    pub(crate) fn confirm_restart(&self, text: String) {
        self.focus();
        self.send(Request::ConfirmRestart { text });
    }

    fn send(&self, request: Request) {
        let mut page = self.page.lock().unwrap_or_else(|e| e.into_inner());
        match &mut *page {
            Page::Loading(held) => held.push(request),
            Page::Listening(channel) => {
                // Best effort: the page is gone only while the app is quitting.
                let _ = channel.send(request);
            }
        }
    }
}

impl App for Remote {
    fn open(&self) -> Arc<OpenWorkspace> {
        Arc::clone(&self.open)
    }

    fn show(&self, card: Show, wait: Option<Wait>) {
        let wait = wait.map(WaitInfo::from);
        self.send(match card {
            Show::File { root, path } => Request::File { root: root.to_string_lossy().into_owned(), path, wait },
            Show::History { root, path, commit } => {
                Request::History { root: root.to_string_lossy().into_owned(), path, commit, wait }
            }
            Show::Terminal { run } => Request::Terminal { run },
        });
    }

    fn focus(&self) {
        let Some(window) = self.app.get_webview_window("main") else { return };
        // Best effort: a window that can't be raised is still there.
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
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
pub(crate) fn listen_remote(remote: State<'_, Arc<Remote>>, requests: Channel<Request>) {
    let mut page = remote.page.lock().unwrap_or_else(|e| e.into_inner());
    if let Page::Loading(held) = &mut *page {
        for request in held.drain(..) {
            // Best effort: the page is gone only while the app is quitting.
            let _ = requests.send(request);
        }
    }
    *page = Page::Listening(requests);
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
