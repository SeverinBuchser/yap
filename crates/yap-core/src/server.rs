//! The CLI's endpoint on `127.0.0.1` (ADR 0005): `yap open`, `yap terminal` and `yap plugin open`
//! post here, and a command run with `--wait` holds its request open until you reply on the Card it
//! opened (issue #6); a Plugin's Card, until its Plugin responds (issue #14) or, in a Card with a
//! prompt bar, you reply (ADR 0016). The endpoint picks the window a command acts on (#20), and
//! checks the request against that window's Workspace before the app shows anything.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use serde::Deserialize;
use tiny_http::{Method, Request, Response};

use crate::outside::check_outside;
use crate::plugin::{PluginError, PluginEvent, Plugins, SendTo};
use crate::reply::{Ending, Waits};
use crate::session::ReplyWait;
use crate::update::Version;
use crate::windows::{RouteError, Routed, WindowId, Windows};
use crate::workspace::{FileAt, Workspace};

/// The port the app listens on and the CLI connects to, unless `YAP_PORT` says otherwise.
pub const PORT: u16 = 4787;

/// How often a command waiting on a Plugin's Card is written to when there's nothing to tell it: a
/// write that fails means it has gone, and its Card closes. The trial (#14) found it shut within a
/// second at this rate, without making any noise.
const KEEPALIVE: Duration = Duration::from_millis(500);

/// The largest body read: far above any real request, so a bad client can't fill the memory. Also
/// the most JSON a Reference's `data` may be (`Reply::new`).
pub(crate) const MAX_BODY: u64 = 1_000_000;

/// A Card the CLI asks the app to show, checked against the Workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Show {
    /// A file, by its Place's root and its path inside it, as a Viewer.
    File { root: PathBuf, path: String },
    /// A file outside the Workspace (#24), by its absolute path, links resolved, as a Viewer.
    Outside { path: PathBuf },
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

/// A Plugin's Card the CLI asks the app to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginCard {
    /// Names the Card to `Plugins::send`, `respond` and `close`, and to a command's messages.
    pub id: u64,
    /// The Plugin's name.
    pub name: String,
    /// The page to load into the Card's sandboxed iframe (`Plugin::page`).
    pub page: String,
    /// What the Plugin's `open` is called with: the JSON the command gave, or `null`.
    pub input: serde_json::Value,
    /// Whether the Card is saved with the Layout and comes back with it (`Plugin::comes_back`).
    pub comes_back: bool,
    /// Whether it has yap's prompt bar under it (`Plugin::has_prompt_bar`).
    pub prompt_bar: bool,
    /// The command waiting on it, when the Card has a prompt bar: its bar is a reply bar until you
    /// reply (ADR 0016).
    pub wait: Option<Wait>,
    /// The Terminal the command ran in (`YAP_TERMINAL`): the Card's Opener, which it never covers
    /// (ADR 0018).
    pub opener: Option<u32>,
    /// Whether a command waits on it (`--wait`): no other Card covers it, and it takes Focus.
    pub waited: bool,
}

/// What the app does for the endpoint. Called on the request's own thread.
pub trait App: Send + Sync {
    /// The windows that are open, each with its Workspace (ADR 0004).
    fn windows(&self) -> &Windows;
    /// The window Terminal `terminal` is in, or `None` when there's no such Terminal.
    fn terminal_window(&self, terminal: u32) -> Option<WindowId>;
    /// Where a window without a Workspace starts its Terminals: your home folder; `None` when the app
    /// can't tell.
    fn home(&self) -> Option<PathBuf>;
    /// Makes the window `window`, which `windows` just opened.
    fn open_window(&self, window: WindowId);
    /// Shows `card` in `window`, at its Home (ADR 0018); with `wait`, an Agent waits on it. `opener` is
    /// the Terminal the command ran in (`YAP_TERMINAL`), which the Card never covers.
    fn show(&self, window: WindowId, card: Show, opener: Option<u32>, wait: Option<Wait>);
    /// The installed Plugins, and the Plugins' Cards that are open.
    fn plugins(&self) -> &Plugins;
    /// Shows a Plugin's `card` in `window`, at its Home (ADR 0018).
    fn open_plugin(&self, window: WindowId, card: PluginCard);
    /// Delivers `message` to the Plugin of Card `id`, as its `receive` gets it.
    fn plugin_message(&self, id: u64, message: serde_json::Value);
    /// Closes the Plugin's Card `id`, as its command has gone.
    fn close_plugin(&self, id: u64);
    /// Brings `window` to the front.
    fn focus(&self, window: WindowId);
    /// Shows Terminal `terminal`'s Agent as blocked while the guard lives; `None` when there's no
    /// such Terminal.
    fn waiting(&self, terminal: u32, message: &str) -> Option<ReplyWait>;
    /// `yap update` installed `version` in place of the running app's install (ADR 0010).
    fn update_installed(&self, version: Version);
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
                "/workspace" => parse(&raw).map_or_else(|e| e, |r| workspace(r, app)),
                "/reopen" => reopen(app),
                "/save" => parse(&raw).map_or_else(|e| e, |r| save(r, app)),
                "/open" => parse(&raw).map_or_else(|e| e, |r| open(r, app, waits)),
                "/terminal" => parse(&raw).map_or_else(|e| e, |r| terminal(r, app)),
                "/updated" => parse(&raw).map_or_else(|e| e, |r| updated(r, app)),
                "/plugin/message" => parse(&raw).map_or_else(|e| e, |r| plugin_message(r, app)),
                "/plugin/send" => parse(&raw).map_or_else(|e| e, |r| plugin_send(r, app)),
                "/plugin/open" => match parse(&raw).and_then(|r| plugin_open(r, app, waits)) {
                    Ok(Opened::Now(answer)) | Err(answer) => answer,
                    Ok(Opened::Waiting(waiting)) => {
                        // The answer is a stream that stays open, so it's written by hand.
                        stream(request.into_writer(), waiting, app, waits);
                        return;
                    }
                },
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
struct PluginOpenRequest {
    /// The installed Plugin's name.
    name: String,
    /// What its `open` is called with, as JSON.
    #[serde(default)]
    input: serde_json::Value,
    #[serde(flatten)]
    wait: WaitRequest,
}

#[derive(Deserialize)]
struct PluginMessageRequest {
    /// The Plugin's Card, as `plugin open --wait` told the command.
    id: u64,
    message: serde_json::Value,
}

#[derive(Deserialize)]
struct PluginSendRequest {
    /// A Plugin's name, or a Card's id.
    to: String,
    message: serde_json::Value,
    /// The Terminal the CLI runs in (`YAP_TERMINAL`).
    #[serde(default)]
    terminal: Option<u32>,
}

#[derive(Deserialize)]
struct WorkspaceRequest {
    /// A folder or a Workspace file, by its absolute path.
    path: PathBuf,
}

#[derive(Deserialize)]
struct SaveRequest {
    /// The Workspace file to write, by its absolute path.
    path: PathBuf,
    #[serde(default)]
    force: bool,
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
struct TerminalRequest {
    #[serde(default)]
    run: Option<String>,
    /// The Terminal the CLI runs in (`YAP_TERMINAL`).
    #[serde(default)]
    terminal: Option<u32>,
}

/// The window a command acts on (#20): that of the Terminal it runs in, else the one whose
/// Workspace holds `path`, else the one used last.
fn route(app: &dyn App, terminal: Option<u32>, path: Option<&Path>) -> Result<Routed, Answer> {
    let terminal = terminal.and_then(|t| app.terminal_window(t));
    app.windows().route(terminal, path).map_err(|e| (409, e.to_string()))
}

/// `yap <path>`: the window that has that folder or Workspace file open comes to the front, else it
/// opens in a new one.
fn workspace(request: WorkspaceRequest, app: &dyn App) -> Answer {
    match app.windows().open(&request.path) {
        Ok(opened) if opened.created => app.open_window(opened.id),
        Ok(opened) => app.focus(opened.id),
        Err(e) => return (409, e.to_string()),
    }
    (200, String::new())
}

/// `yap` with no folder to open (a launcher's `--last`, or Finder), when yap runs already: its window
/// used last comes to the front, or with none open the Workspace whose window closed last opens.
fn reopen(app: &dyn App) -> Answer {
    if let Some(front) = app.windows().front() {
        app.focus(front);
        return (200, String::new());
    }
    match app.windows().reopen(app.home().as_deref()) {
        Some(opened) => {
            app.open_window(opened.id);
            (200, String::new())
        }
        None => (409, "can't tell which folder to open: HOME isn't set".to_owned()),
    }
}

/// `yap save`: the Workspace of the window the command acts on, as a Workspace file.
fn save(request: SaveRequest, app: &dyn App) -> Answer {
    let routed = match route(app, request.terminal, None) {
        Ok(routed) => routed,
        Err(answer) => return answer,
    };
    match routed.open.save(&request.path, request.force) {
        Ok(()) => {
            app.windows().changed();
            (200, String::new())
        }
        Err(e) => (409, e.to_string()),
    }
}

/// `yap open`: any readable file as a Viewer (#24). The window is that of the Terminal it runs in,
/// else the one whose Workspace holds it, else the one used last; with no window open, a new one
/// without a Workspace.
fn open(request: OpenRequest, app: &dyn App, waits: &Waits) -> Answer {
    // No window shows a file that isn't there, whichever it is routed to.
    if let Err(message) = check_file(&request.path) {
        return (409, message);
    }
    let terminal = request.wait.terminal.and_then(|t| app.terminal_window(t));
    let routed = match app.windows().route_file(terminal, &request.path) {
        Ok(routed) => routed,
        Err(RouteError::NoWindow) => match app.home() {
            Some(home) => {
                let opened = app.windows().open_empty(&home);
                if opened.created {
                    app.open_window(opened.id);
                }
                Routed { id: opened.id, open: opened.open }
            }
            None => return (409, "can't tell which folder to open: HOME isn't set".to_owned()),
        },
        Err(e) => return (409, e.to_string()),
    };
    match check_open(&request.path, &routed.open.workspace()) {
        Ok(card) => show(app, waits, routed.id, card, request.wait),
        Err(message) => (409, message),
    }
}

/// Why `path` isn't a file `yap open` can show, if it isn't: a folder, a device, a socket, a pipe, a
/// file that isn't there or one yap can't read.
pub fn check_file(path: &Path) -> Result<(), String> {
    check_outside(path).map(drop).map_err(|e| e.to_string())
}

/// The Viewer that `yap open` shows for `path` in `workspace`, or why it shows none.
pub fn check_open(path: &Path, workspace: &Workspace) -> Result<Show, String> {
    match workspace.file_at(path).map_err(|e| e.to_string())? {
        FileAt::Inside { place, path } => Ok(Show::File { root: place.root().to_path_buf(), path }),
        FileAt::Outside(path) => Ok(Show::Outside { path }),
    }
}

#[derive(Deserialize)]
struct UpdatedRequest {
    /// The version `yap update` installed.
    version: String,
}

/// `yap update`: the app's menu offers the restart into the version just installed.
fn updated(request: UpdatedRequest, app: &dyn App) -> Answer {
    match request.version.parse() {
        Ok(version) => {
            app.update_installed(version);
            (200, String::new())
        }
        Err(e) => (400, e.to_string()),
    }
}

/// `yap terminal`: a new Terminal in the Workspace root of the window the command acts on.
fn terminal(request: TerminalRequest, app: &dyn App) -> Answer {
    match route(app, request.terminal, None) {
        Ok(routed) => {
            let run = request.run.filter(|r| !r.trim().is_empty());
            app.show(routed.id, Show::Terminal { run }, request.terminal, None);
            (200, String::new())
        }
        Err(answer) => answer,
    }
}

/// What `yap plugin open` came to: done, or a command waiting on the Card.
enum Opened {
    Now(Answer),
    Waiting(Waiting),
}

/// A command waiting on a Plugin's Card.
struct Waiting {
    id: u64,
    events: Receiver<PluginEvent>,
    /// The Agent that ran the command shows as blocked while the guard lives.
    _blocked: Option<ReplyWait>,
    /// The wait for your Reply in the Card's reply bar, when it has a prompt bar: its id, and where
    /// its ending arrives.
    reply: Option<(u64, Receiver<Ending>)>,
}

/// `yap plugin open`: the Plugin's Card, at its Home (ADR 0018) in the window the command acts
/// on, with the file's JSON as its input (#14). With `--wait`, the answer stays open (`stream`).
fn plugin_open(request: PluginOpenRequest, app: &dyn App, waits: &Waits) -> Result<Opened, Answer> {
    let plugin = app.plugins().load(&request.name).map_err(|e| (409, e.to_string()))?;
    let routed = route(app, request.wait.terminal, None)?;
    let (id, events) = app.plugins().open_card(routed.id, request.wait.wait, &plugin, request.input.clone());
    // Blocked while it waits: the Agent itself reports working while its command runs.
    let asked = request.wait.message.filter(|m| !m.is_empty());
    let blocked = events.as_ref().and_then(|_| {
        let message = asked.clone().unwrap_or_else(|| format!("The {} Card waits for you", plugin.name));
        request.wait.terminal.and_then(|t| app.waiting(t, &message))
    });
    // A Card with a prompt bar also takes your Reply, as a Viewer does.
    let reply = events.as_ref().filter(|_| plugin.has_prompt_bar()).map(|_| waits.open());
    let wait = reply.as_ref().map(|(wait, _)| Wait {
        id: *wait,
        terminal: request.wait.terminal,
        message: asked.unwrap_or_default(),
    });
    let card = PluginCard {
        id,
        name: plugin.name.clone(),
        page: plugin.page(),
        input: request.input,
        comes_back: plugin.comes_back(),
        prompt_bar: plugin.has_prompt_bar(),
        wait,
        opener: request.wait.terminal,
        waited: events.is_some(),
    };
    app.open_plugin(routed.id, card);
    Ok(match events {
        Some(events) => Opened::Waiting(Waiting { id, events, _blocked: blocked, reply }),
        None => Opened::Now((200, String::new())),
    })
}

/// `yap plugin open … --wait`: tells the command, one JSON object per line, that the Card `opened`
/// with its `id`, each `message` its Plugin sends, and how it ended: `response`, `closed`, or, in a
/// Card with a prompt bar, `reply`. A blank line every `KEEPALIVE` finds out whether the command has
/// gone, which closes the Card. If yap quits the stream just stops, so the command can tell that
/// from you closing the Card.
fn stream(out: Box<dyn Write + Send>, waiting: Waiting, app: &dyn App, waits: &Waits) {
    let Waiting { id, events, _blocked, reply } = waiting;
    let Some((wait, ending)) = reply else {
        send_events(out, id, &events, app, &|| ());
        return;
    };
    std::thread::scope(|scope| {
        // Your Reply reaches the command as the Card's events do: the Card hands it on.
        scope.spawn(move || {
            if let Ok(Ending::Replied(reply)) = ending.recv() {
                // The command may have gone already; the Reply then has no one to reach.
                let _ = app.plugins().replied(id, reply);
            }
        });
        // The wait goes before the command hears the Card ended, so no Reply lands after that,
        // and with it goes the thread above.
        let end_wait = || {
            let _ = waits.close(wait);
        };
        send_events(out, id, &events, app, &end_wait);
        end_wait();
    });
}

/// Writes the Card's `events` to the command, as `stream` says, until one ends it. `ending` runs
/// before the command hears the ending.
fn send_events(
    mut out: Box<dyn Write + Send>,
    id: u64,
    events: &Receiver<PluginEvent>,
    app: &dyn App,
    ending: &dyn Fn(),
) {
    let write = |out: &mut Box<dyn Write + Send>, text: &str| out.write_all(text.as_bytes()).and_then(|()| out.flush());
    let line = |value: serde_json::Value| format!("{value}\n");
    let head = "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nConnection: close\r\n\r\n";
    let mut result =
        write(&mut out, head).and_then(|()| write(&mut out, &line(serde_json::json!({ "kind": "opened", "id": id }))));
    while result.is_ok() {
        result = match events.recv_timeout(KEEPALIVE) {
            Ok(PluginEvent::Message(message)) => {
                write(&mut out, &line(serde_json::json!({ "kind": "message", "message": message })))
            }
            Ok(PluginEvent::Response(response)) => {
                ending();
                // Best effort: the Card has ended either way, and a command that went before it
                // read the ending has no one left to tell.
                let _ = write(&mut out, &line(serde_json::json!({ "kind": "response", "response": response })));
                return;
            }
            Ok(PluginEvent::Closed) => {
                ending();
                // Best effort, as for the response above.
                let _ = write(&mut out, &line(serde_json::json!({ "kind": "closed" })));
                return;
            }
            Ok(PluginEvent::Replied(reply)) => {
                ending();
                // Best effort, as above. The Card stays open.
                let _ = write(&mut out, &line(serde_json::json!({ "kind": "reply", "reply": reply })));
                return;
            }
            Err(RecvTimeoutError::Timeout) => write(&mut out, "\n"),
            // The app is quitting.
            Err(RecvTimeoutError::Disconnected) => return,
        };
    }
    // The command has gone: its Card goes with it.
    app.plugins().forget(id);
    app.close_plugin(id);
}

/// `yap plugin open … --messages`: a message from the command, to the Card's Backend, or without one
/// to its Frontend's `receive`.
fn plugin_message(request: PluginMessageRequest, app: &dyn App) -> Answer {
    if !app.plugins().is_waiting(request.id) {
        return (409, PluginError::NotWaiting.to_string());
    }
    deliver(app, request.id, request.message)
}

/// `yap plugin send`: a message to every Card of a Plugin in the window the command acts on, or to
/// one Card (ADR 0013). It only delivers: nothing waits for an answer.
fn plugin_send(request: PluginSendRequest, app: &dyn App) -> Answer {
    let to = SendTo::parse(&request.to);
    let window = match route(app, request.terminal, None) {
        Ok(routed) => routed.id,
        Err(answer) => return answer,
    };
    let ids = match app.plugins().cards_for(window, &to) {
        Ok(ids) => ids,
        Err(e) => return (409, e.to_string()),
    };
    for id in ids {
        let answer = deliver(app, id, request.message.clone());
        if answer.0 != 200 {
            return answer;
        }
    }
    (200, String::new())
}

/// Hands the command line's `message` to Card `id`: its Backend takes it, or its Frontend.
fn deliver(app: &dyn App, id: u64, message: serde_json::Value) -> Answer {
    match app.plugins().command_message(id, message) {
        Ok(Some(message)) => {
            app.plugin_message(id, message);
            (200, String::new())
        }
        Ok(None) => (200, String::new()),
        Err(e) => (409, e.to_string()),
    }
}

/// Shows `card`, and with `--wait` holds the request until you reply or close it.
fn show(app: &dyn App, waits: &Waits, window: WindowId, card: Show, request: WaitRequest) -> Answer {
    if !request.wait {
        app.show(window, card, request.terminal, None);
        return (200, String::new());
    }
    let (id, ending) = waits.open();
    let message = request.message.unwrap_or_default();
    // Blocked while it waits: the Agent itself reports working while its command runs.
    let _blocked = request.terminal.and_then(|t| app.waiting(t, &message));
    app.show(window, card, request.terminal, Some(Wait { id, terminal: request.terminal, message }));
    match ending.recv() {
        Ok(ending) => (200, ending.output()),
        Err(_) => {
            waits.forget(id);
            (500, "the yap app quit before you replied".to_owned())
        }
    }
}

/// The absolute path `path` names, resolved against `dir` when it's relative.
pub fn absolute(path: &Path, dir: &Path) -> PathBuf {
    if path.is_absolute() { path.to_path_buf() } else { dir.join(path) }
}
