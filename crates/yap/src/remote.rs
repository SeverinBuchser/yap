//! What the CLI asks of the window (ADR 0005): the endpoint's `App`, which hands the page the Cards
//! to show, and the Tauri commands that answer an Agent waiting for a Reply (issue #6).

use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};

use yap_core::server::{App, Show, Wait};
use yap_core::{Reference, Reply, ReplyWait, Waits, Workspace};

use crate::terminals::Sessions;

/// A Card the CLI asked for, as the page takes it.
#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Request {
    File { root: String, path: String, wait: Option<WaitInfo> },
    History { root: String, path: Option<String>, commit: Option<String>, wait: Option<WaitInfo> },
    Terminal { run: Option<String> },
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
    workspace: Arc<Workspace>,
    sessions: Arc<Sessions>,
    page: Mutex<Page>,
}

impl Remote {
    pub(crate) fn new(app: AppHandle, workspace: Arc<Workspace>, sessions: Arc<Sessions>) -> Self {
        Self { app, workspace, sessions, page: Mutex::new(Page::Loading(Vec::new())) }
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
    fn workspace(&self) -> Arc<Workspace> {
        Arc::clone(&self.workspace)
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
