//! The CLI's endpoint on `127.0.0.1` (ADR 0005): `yap open`, `yap history` and `yap terminal` post
//! here, and a command run with `--wait` holds its request open until you reply on the Card it
//! opened (issue #6). The endpoint checks every request against the window's Workspace before the app
//! shows anything.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;
use tiny_http::{Method, Request, Response};

use crate::place::PlaceError;
use crate::reply::Waits;
use crate::session::ReplyWait;
use crate::workspace::Workspace;

/// The port the app listens on and the CLI connects to, unless `YAP_PORT` says otherwise.
pub const PORT: u16 = 4787;

/// The largest body read: far above any real request, so a bad client can't fill the memory.
const MAX_BODY: u64 = 1_000_000;

/// A Card the CLI asks the app to show, checked against the Workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Show {
    /// A file, by its Place's root and its path inside it, as a Viewer.
    File { root: PathBuf, path: String },
    /// The History of the Place at `root`, narrowed to a file and with a commit (its full hash)
    /// selected, when given.
    History { root: PathBuf, path: Option<String>, commit: Option<String> },
    /// A new Terminal, running `run` at its prompt when given.
    Terminal { run: Option<String> },
}

/// An Agent waiting for your Reply on the Card it showed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wait {
    /// Names the wait when you reply (`Waits::reply`).
    pub id: u64,
    /// The Terminal the Agent runs in (`YAP_TERMINAL`), when it said.
    pub terminal: Option<u32>,
    /// What the Agent asks, shown in the reply bar. Empty when it asked nothing.
    pub message: String,
}

/// What the app does for the endpoint. Called on the request's own thread.
pub trait App: Send + Sync {
    /// The window's Workspace (ADR 0004).
    fn workspace(&self) -> Arc<Workspace>;
    /// Shows `card`, as a tab on the Card used last; with `wait`, an Agent waits on it.
    fn show(&self, card: Show, wait: Option<Wait>);
    /// Brings the window to the front.
    fn focus(&self);
    /// Shows Terminal `terminal`'s Agent as blocked while the guard lives; `None` when there's no
    /// such Terminal.
    fn waiting(&self, terminal: u32, message: &str) -> Option<ReplyWait>;
}

/// Why the endpoint couldn't start.
#[derive(Debug, thiserror::Error)]
#[error("can't listen on 127.0.0.1:{port}: {message}; is another yap already running? Run this one with YAP_PORT")]
pub struct BindError {
    port: u16,
    message: String,
}

/// The bound endpoint, not serving yet.
pub struct Server {
    http: tiny_http::Server,
    port: u16,
}

impl Server {
    /// Binds `127.0.0.1:port`; port 0 picks a free one, for tests.
    pub fn bind(port: u16) -> Result<Self, BindError> {
        let http =
            tiny_http::Server::http(("127.0.0.1", port)).map_err(|e| BindError { port, message: e.to_string() })?;
        let port = http.server_addr().to_ip().map_or(port, |a| a.port());
        Ok(Self { http, port })
    }

    /// The port it is bound to.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Answers requests until the process ends, each on its own thread, since a request that waits
    /// stays open until you reply.
    pub fn serve(self, app: Arc<dyn App>, waits: Arc<Waits>) {
        for request in self.http.incoming_requests() {
            let (app, waits) = (Arc::clone(&app), Arc::clone(&waits));
            let port = self.port;
            std::thread::spawn(move || handle(request, port, app.as_ref(), &waits));
        }
    }
}

/// What the endpoint answers: a status, and the text the CLI prints (stdout on 200, else stderr).
type Answer = (u16, String);

fn handle(mut request: Request, port: u16, app: &dyn App, waits: &Waits) {
    let header = |name: &str| {
        request
            .headers()
            .iter()
            .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name))
            .map(|h| h.value.to_string())
            .unwrap_or_default()
    };
    let (host, content_type) = (header("Host"), header("Content-Type"));
    // The Host check blocks DNS rebinding; requiring JSON forces a CORS preflight, so web pages
    // can't post (ADR 0005).
    let (status, body) = if host != format!("127.0.0.1:{port}") && host != format!("localhost:{port}") {
        (403, "forbidden".to_owned())
    } else if *request.method() != Method::Post {
        (404, "not found".to_owned())
    } else if !content_type.starts_with("application/json") {
        (415, "expected application/json".to_owned())
    } else {
        let url = request.url().to_owned();
        match read_body(&mut request) {
            Err(refusal) => refusal,
            Ok(raw) => match url.as_str() {
                "/open" => parse(&raw).map_or_else(|e| e, |r| open(r, app, waits)),
                "/history" => parse(&raw).map_or_else(|e| e, |r| history(r, app, waits)),
                "/terminal" => parse(&raw).map_or_else(|e| e, |r| terminal(r, app)),
                _ => (404, "not found".to_owned()),
            },
        }
    };
    // The client may have gone; there's no one left to tell.
    let _ = request.respond(Response::from_string(body).with_status_code(status));
}

fn read_body(request: &mut Request) -> Result<String, Answer> {
    let mut raw = String::new();
    request.as_reader().take(MAX_BODY).read_to_string(&mut raw).map_err(|_| (400, "body must be UTF-8".to_owned()))?;
    Ok(raw)
}

fn parse<T: for<'de> Deserialize<'de>>(raw: &str) -> Result<T, Answer> {
    serde_json::from_str(raw).map_err(|e| (400, format!("invalid request: {e}")))
}

/// How an Agent asks to wait for a Reply, on the commands that open things.
#[derive(Deserialize, Default)]
struct WaitRequest {
    #[serde(default)]
    wait: bool,
    #[serde(default)]
    message: Option<String>,
    /// The Terminal the CLI runs in (`YAP_TERMINAL`).
    #[serde(default)]
    terminal: Option<u32>,
}

#[derive(Deserialize)]
struct OpenRequest {
    /// An absolute path: the CLI resolves it against its own working directory.
    path: PathBuf,
    #[serde(flatten)]
    wait: WaitRequest,
}

#[derive(Deserialize)]
struct HistoryRequest {
    #[serde(default)]
    path: Option<PathBuf>,
    #[serde(default)]
    commit: Option<String>,
    /// The CLI's own working directory: without a path, its checkout's History is shown.
    #[serde(default)]
    dir: Option<PathBuf>,
    #[serde(flatten)]
    wait: WaitRequest,
}

#[derive(Deserialize)]
struct TerminalRequest {
    #[serde(default)]
    run: Option<String>,
}

/// `yap open`: a file of the Workspace as a Viewer, or, for a folder, the window that has it as its
/// Workspace.
fn open(request: OpenRequest, app: &dyn App, waits: &Waits) -> Answer {
    let workspace = app.workspace();
    if request.path.is_dir() {
        if request.wait.wait {
            return (400, "--wait shows a file or the History, not a folder".to_owned());
        }
        return match Workspace::of_folder(&request.path) {
            Ok(found) if found.root() == workspace.root() => {
                app.focus();
                (200, String::new())
            }
            Ok(found) => (
                409,
                format!(
                    "yap has another Workspace open ({}); open {} once several windows exist (#20)",
                    workspace.root().display(),
                    found.root().display()
                ),
            ),
            Err(e) => (409, e.to_string()),
        };
    }
    if !request.path.is_file() {
        return (409, format!("there's no file at {}", request.path.display()));
    }
    match workspace.path_of(&request.path) {
        Ok((place, path)) => show(app, waits, Show::File { root: place.root().to_path_buf(), path }, request.wait),
        Err(e) => refused(&e, &workspace),
    }
}

/// `yap history`: the History of a checkout in the Workspace, narrowed to a file and with a commit
/// selected. Without a path, it's the checkout the command runs in, else the Workspace root's.
fn history(request: HistoryRequest, app: &dyn App, waits: &Waits) -> Answer {
    let workspace = app.workspace();
    let (place, path) = match &request.path {
        Some(path) => match workspace.path_of(path) {
            Ok((place, _)) if !place.in_git() => return no_history(place.root()),
            Ok((place, path)) => (place, Some(path).filter(|p| !p.is_empty())),
            Err(e) => return refused(&e, &workspace),
        },
        None => {
            let here = request.dir.as_deref().and_then(|dir| workspace.path_of(dir).ok()).map(|(place, _)| place);
            match here.filter(|place| place.in_git()).or_else(|| workspace.history_place()) {
                Some(place) => (place, None),
                None => return no_history(workspace.root()),
            }
        }
    };
    let commit = match request.commit.as_deref().map(|c| place.commit(c)).transpose() {
        Ok(commit) => commit,
        Err(e) => return (409, e.to_string()),
    };
    show(app, waits, Show::History { root: place.root().to_path_buf(), path, commit }, request.wait)
}

fn no_history(folder: &Path) -> Answer {
    (409, format!("{} isn't in a git repository, so it has no History", folder.display()))
}

/// `yap terminal`: a new Terminal in the Workspace root.
fn terminal(request: TerminalRequest, app: &dyn App) -> Answer {
    app.show(Show::Terminal { run: request.run.filter(|r| !r.trim().is_empty()) }, None);
    (200, String::new())
}

/// Shows `card`, and with `--wait` holds the request until you reply or close it.
fn show(app: &dyn App, waits: &Waits, card: Show, request: WaitRequest) -> Answer {
    if !request.wait {
        app.show(card, None);
        return (200, String::new());
    }
    let (id, ending) = waits.open();
    let message = request.message.unwrap_or_default();
    // Blocked while it waits: the Agent itself reports working while its command runs.
    let _blocked = request.terminal.and_then(|t| app.waiting(t, &message));
    app.show(card, Some(Wait { id, terminal: request.terminal, message }));
    match ending.recv() {
        Ok(ending) => (200, ending.output()),
        Err(_) => {
            waits.forget(id);
            (500, "the yap app quit before you replied".to_owned())
        }
    }
}

fn refused(error: &PlaceError, workspace: &Workspace) -> Answer {
    match error {
        PlaceError::Outside(path) => {
            (409, format!("{path} is outside the Workspace yap has open ({})", workspace.root().display()))
        }
        e => (409, e.to_string()),
    }
}

/// The absolute path `path` names, resolved against `dir` when it's relative.
pub fn absolute(path: &Path, dir: &Path) -> PathBuf {
    if path.is_absolute() { path.to_path_buf() } else { dir.join(path) }
}
