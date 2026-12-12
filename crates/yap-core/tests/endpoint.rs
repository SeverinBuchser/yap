//! Seam B: the CLI's endpoint over real HTTP on `127.0.0.1`, driven by the client the CLI uses,
//! with a fake app (`App`) that records what it was asked to show.

mod common;

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use common::Folder;
use common::session::{Home, Running, wait_until};
use yap_core::client::{self, ClientError};
use yap_core::client::{PluginEnd, PluginSignal};
use yap_core::server::{App, PluginCard, Server, Show, Wait};
use yap_core::update::Version;
use yap_core::{Plugins, Program, Reference, Reply, ReplyWait, Store, Waits, WindowId, Windows};

#[derive(Default)]
struct Shown {
    cards: Vec<(WindowId, Show, Option<Wait>)>,
    /// The Opener of each Card in `cards`: the Terminal its command ran in.
    openers: Vec<Option<u32>>,
    focused: Vec<WindowId>,
    made: Vec<WindowId>,
    waiting: Vec<(u32, String)>,
    updated: Vec<Version>,
    plugin_cards: Vec<(WindowId, PluginCard)>,
    /// What commands sent to Plugins, and the Plugins' Cards the app closed.
    plugin_messages: Vec<(u64, serde_json::Value)>,
    plugin_closed: Vec<u64>,
}

struct FakeApp {
    windows: Windows,
    shown: Mutex<Shown>,
    /// Which window each Terminal is in.
    terminals: Mutex<HashMap<u32, WindowId>>,
    /// The Session standing in for Terminal 7.
    terminal: Option<Arc<Running>>,
    /// Your home folder.
    home: Option<std::path::PathBuf>,
    plugins: Plugins,
}

impl App for FakeApp {
    fn windows(&self) -> &Windows {
        &self.windows
    }

    fn terminal_window(&self, terminal: u32) -> Option<WindowId> {
        self.terminals.lock().unwrap().get(&terminal).copied()
    }

    fn home(&self) -> Option<std::path::PathBuf> {
        self.home.clone()
    }

    fn open_window(&self, window: WindowId) {
        self.shown.lock().unwrap().made.push(window);
    }

    fn show(&self, window: WindowId, card: Show, opener: Option<u32>, wait: Option<Wait>) {
        let mut shown = self.shown.lock().unwrap();
        shown.cards.push((window, card, wait));
        shown.openers.push(opener);
    }

    fn focus(&self, window: WindowId) {
        self.shown.lock().unwrap().focused.push(window);
    }

    fn plugins(&self) -> &Plugins {
        &self.plugins
    }

    fn open_plugin(&self, window: WindowId, card: PluginCard) {
        self.shown.lock().unwrap().plugin_cards.push((window, card));
    }

    fn plugin_message(&self, id: u64, message: serde_json::Value) {
        self.shown.lock().unwrap().plugin_messages.push((id, message));
    }

    fn close_plugin(&self, id: u64) {
        self.shown.lock().unwrap().plugin_closed.push(id);
    }

    fn waiting(&self, terminal: u32, message: &str) -> Option<ReplyWait> {
        self.shown.lock().unwrap().waiting.push((terminal, message.to_owned()));
        let running = self.terminal.as_ref().filter(|_| terminal == 7)?;
        Some(running.session.wait_for_reply(message))
    }

    fn update_installed(&self, version: Version) {
        self.shown.lock().unwrap().updated.push(version);
    }
}

struct Endpoint {
    port: u16,
    app: Arc<FakeApp>,
    waits: Arc<Waits>,
    folder: Folder,
    /// The window of `folder`.
    window: WindowId,
    /// Where yap's own data is, as the windows remember themselves.
    _data: Folder,
}

fn start() -> Endpoint {
    start_with(None)
}

fn start_with(terminal: Option<Arc<Running>>) -> Endpoint {
    let folder = Folder::repo(&[("src/auth.rs", "fn login() {}\n"), ("README.md", "# hi\n")]);
    let server = Server::bind(0).unwrap();
    let port = server.port();
    let data = Folder::new();
    let windows = Windows::new(None, Store::new(data.path().join("yap")));
    let window = windows.open(folder.path()).unwrap().id;
    let home = Some(data.path().to_path_buf());
    let plugins = Plugins::new(data.path().join("plugins"));
    plugins.install(&echo_plugin(), |_| true).unwrap();
    plugins.install(&fixture("note"), |_| true).unwrap();
    let app =
        Arc::new(FakeApp { windows, shown: Mutex::default(), terminals: Mutex::default(), terminal, home, plugins });
    let waits = Arc::new(Waits::new());
    let (a, w) = (Arc::clone(&app), Arc::clone(&waits));
    std::thread::spawn(move || server.serve(a, w));
    Endpoint { port, app, waits, folder, window, _data: data }
}

impl Endpoint {
    fn post(&self, path: &str, body: serde_json::Value) -> Result<String, ClientError> {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        client::post(&mut stream, self.port, path, &body.to_string())
    }

    /// Posts on a thread of its own, for a request that waits.
    fn post_waiting(&self, path: &'static str, body: serde_json::Value) -> JoinHandle<Result<String, ClientError>> {
        let port = self.port;
        std::thread::spawn(move || {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
            client::post(&mut stream, port, path, &body.to_string())
        })
    }

    fn file(&self, path: &str) -> String {
        self.folder.path().join(path).to_string_lossy().into_owned()
    }

    fn cards(&self) -> Vec<(Show, Option<Wait>)> {
        self.shown().into_iter().map(|(_, card, wait)| (card, wait)).collect()
    }

    /// What the app was asked to show, and in which window.
    fn shown(&self) -> Vec<(WindowId, Show, Option<Wait>)> {
        self.app.shown.lock().unwrap().cards.clone()
    }

    /// Opens another Workspace, as `yap <folder>` would, and returns it with its window.
    fn another_window(&self) -> (Folder, WindowId) {
        let other = Folder::repo(&[("lib/mod.rs", "fn other() {}\n")]);
        self.post("/workspace", serde_json::json!({ "path": other.path() })).unwrap();
        let id = *self.app.windows.ids().first().unwrap();
        (other, id)
    }

    /// The wait the app was handed, once it has been.
    fn wait(&self) -> Wait {
        wait_until(|| self.cards().iter().any(|(_, w)| w.is_some()), "nothing waited");
        self.cards().into_iter().find_map(|(_, w)| w).unwrap()
    }
}

/// The Plugin in `tests/fixtures/echo`, installed in every endpoint.
fn echo_plugin() -> std::path::PathBuf {
    fixture("echo")
}

/// The Plugin in `tests/fixtures/<name>`: `note` has a prompt bar, and is installed in every endpoint.
fn fixture(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

/// Sends `request` as raw HTTP and returns the status line.
fn raw(port: u16, request: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response.lines().next().unwrap_or_default().to_owned()
}

#[test]
fn a_request_for_another_host_is_refused() {
    let endpoint = start();

    let status = raw(
        endpoint.port,
        "POST /terminal HTTP/1.1\r\nHost: evil.example:80\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
    );

    assert!(status.contains("403"), "{status}");
    assert!(endpoint.cards().is_empty());
}

#[test]
fn a_request_that_isnt_json_is_refused() {
    let endpoint = start();
    let port = endpoint.port;

    let status = raw(
        port,
        &format!(
            "POST /terminal HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}"
        ),
    );

    assert!(status.contains("415"), "{status}");
}

#[test]
fn opening_a_file_of_the_workspace_shows_it_as_a_viewer() {
    let endpoint = start();

    let printed = endpoint.post("/open", serde_json::json!({ "path": endpoint.file("src/auth.rs") })).unwrap();

    assert_eq!(printed, "");
    assert_eq!(
        endpoint.cards(),
        vec![(Show::File { root: endpoint.folder.path().into(), path: "src/auth.rs".into() }, None)]
    );
}

#[test]
fn opening_a_file_outside_the_workspace_shows_it_in_the_window_used_last() {
    let endpoint = start();
    let elsewhere = Folder::new();
    elsewhere.write("notes.md", "hi");

    endpoint.post("/open", serde_json::json!({ "path": elsewhere.path().join("notes.md") })).unwrap();

    let expected = Show::Outside { path: elsewhere.path().join("notes.md") };
    assert_eq!(endpoint.shown(), vec![(endpoint.window, expected, None)]);
}

#[test]
fn opening_a_folder_a_pipe_or_a_file_that_cant_be_read_is_refused() {
    let endpoint = start();

    for path in [endpoint.folder.path(), std::path::Path::new("/dev/null"), &endpoint.folder.path().join("nope")] {
        let result = endpoint.post("/open", serde_json::json!({ "path": path }));
        assert!(matches!(result, Err(ClientError::Refused(_))), "{path:?}: {result:?}");
    }
    assert!(endpoint.cards().is_empty());
}

#[test]
fn with_no_window_open_a_file_opens_a_window_without_a_workspace_and_shows_it_there() {
    let endpoint = start();
    endpoint.app.windows.closed(endpoint.window);
    let elsewhere = Folder::new();
    elsewhere.write("notes.md", "hi");

    endpoint.post("/open", serde_json::json!({ "path": elsewhere.path().join("notes.md") })).unwrap();

    let shown = endpoint.shown();
    let made = endpoint.app.shown.lock().unwrap().made.clone();
    assert_eq!(made.len(), 1);
    assert_eq!(shown, vec![(made[0], Show::Outside { path: elsewhere.path().join("notes.md") }, None)]);
    assert!(endpoint.app.windows.get(made[0]).unwrap().is_empty());
}

#[test]
fn the_window_without_a_workspace_takes_the_next_file_too() {
    let endpoint = start();
    endpoint.app.windows.closed(endpoint.window);
    let elsewhere = Folder::new();
    elsewhere.write("a.md", "a");
    elsewhere.write("b.md", "b");

    endpoint.post("/open", serde_json::json!({ "path": elsewhere.path().join("a.md") })).unwrap();
    endpoint.post("/open", serde_json::json!({ "path": elsewhere.path().join("b.md") })).unwrap();

    assert_eq!(endpoint.app.shown.lock().unwrap().made.len(), 1);
    assert_eq!(endpoint.cards().len(), 2);
}

#[test]
fn opening_a_file_that_doesnt_exist_is_refused() {
    let endpoint = start();

    let result = endpoint.post("/open", serde_json::json!({ "path": endpoint.file("src/gone.rs") }));

    assert!(matches!(result, Err(ClientError::Refused(_))), "{result:?}");
}

#[test]
fn showing_a_folder_as_a_file_is_refused_naming_the_right_command() {
    let endpoint = start();

    let result = endpoint.post("/open", serde_json::json!({ "path": endpoint.file("src") }));

    let Err(ClientError::Refused(message)) = result else { panic!("{result:?}") };
    assert!(message.contains("open it as the Workspace with `yap "), "{message}");
}

#[test]
fn showing_a_workspace_file_shows_its_text() {
    let endpoint = start();
    endpoint.folder.write("app.yap-workspace", "{}");

    endpoint.post("/open", serde_json::json!({ "path": endpoint.file("app.yap-workspace") })).unwrap();

    let expected = Show::File { root: endpoint.folder.path().into(), path: "app.yap-workspace".into() };
    assert_eq!(endpoint.cards(), vec![(expected, None)]);
}

#[test]
fn opening_the_workspace_again_brings_its_window_forward() {
    let endpoint = start();

    endpoint.post("/workspace", serde_json::json!({ "path": endpoint.file("src") })).unwrap();

    let shown = endpoint.app.shown.lock().unwrap();
    assert_eq!((shown.focused.clone(), shown.made.len()), (vec![endpoint.window], 0));
}

#[test]
fn starting_yap_with_no_folder_while_it_runs_brings_its_window_forward() {
    let endpoint = start();

    endpoint.post("/reopen", serde_json::json!({})).unwrap();

    let shown = endpoint.app.shown.lock().unwrap();
    assert_eq!((shown.focused.clone(), shown.made.len()), (vec![endpoint.window], 0));
}

#[test]
fn starting_yap_with_no_folder_and_no_window_open_reopens_the_workspace_closed_last() {
    let endpoint = start();
    endpoint.app.windows.closed(endpoint.window);

    endpoint.post("/reopen", serde_json::json!({})).unwrap();

    let shown = endpoint.app.shown.lock().unwrap();
    assert_eq!(shown.made.len(), 1);
    let reopened = endpoint.app.windows.get(shown.made[0]).unwrap();
    assert_eq!(reopened.identity(), endpoint.folder.path());
}

#[test]
fn opening_another_workspace_opens_a_new_window_and_opening_it_again_brings_it_forward() {
    let endpoint = start();
    let other = Folder::repo(&[("lib/mod.rs", "fn other() {}\n")]);

    endpoint.post("/workspace", serde_json::json!({ "path": other.path() })).unwrap();
    endpoint.post("/workspace", serde_json::json!({ "path": other.path().join("lib") })).unwrap();

    let shown = endpoint.app.shown.lock().unwrap();
    assert_eq!(shown.made.len(), 1);
    assert_eq!(shown.focused, shown.made);
    assert_ne!(shown.made[0], endpoint.window);
}

#[test]
fn a_workspace_that_doesnt_open_makes_no_window() {
    let endpoint = start();

    let result = endpoint.post("/workspace", serde_json::json!({ "path": endpoint.file("gone") }));

    assert!(matches!(result, Err(ClientError::Refused(_))), "{result:?}");
    assert!(endpoint.app.shown.lock().unwrap().made.is_empty());
}

#[test]
fn a_command_in_a_terminal_acts_on_that_terminals_window() {
    let endpoint = start();
    let (_other, in_other) = endpoint.another_window();
    endpoint.app.terminals.lock().unwrap().insert(4, endpoint.window);

    endpoint.post("/terminal", serde_json::json!({ "terminal": 4 })).unwrap();
    endpoint.post("/open", serde_json::json!({ "path": endpoint.file("README.md"), "terminal": 4 })).unwrap();

    let windows: Vec<_> = endpoint.shown().into_iter().map(|(window, ..)| window).collect();
    assert_eq!(windows, [endpoint.window, endpoint.window]);
    assert_ne!(in_other, endpoint.window);
}

#[test]
fn a_command_in_a_terminal_names_it_as_the_opener_of_what_it_shows() {
    let endpoint = start();
    endpoint.app.terminals.lock().unwrap().insert(4, endpoint.window);

    endpoint.post("/open", serde_json::json!({ "path": endpoint.file("README.md"), "terminal": 4 })).unwrap();
    endpoint.post("/terminal", serde_json::json!({ "terminal": 4 })).unwrap();

    assert_eq!(endpoint.app.shown.lock().unwrap().openers, [Some(4), Some(4)]);
}

#[test]
fn a_command_in_a_terminal_that_waits_names_it_as_the_opener_too() {
    let endpoint = start();
    endpoint.app.terminals.lock().unwrap().insert(4, endpoint.window);

    let body = serde_json::json!({ "path": endpoint.file("README.md"), "terminal": 4, "wait": true });
    let waiting = endpoint.post_waiting("/open", body);
    wait_until(|| endpoint.shown().len() == 1, "the waited-on file wasn't shown");

    assert_eq!(endpoint.app.shown.lock().unwrap().openers, [Some(4)]);
    let id = endpoint.cards()[0].1.as_ref().unwrap().id;
    endpoint.waits.reply(id, Reply::Done).unwrap();
    waiting.join().unwrap().unwrap();
}

#[test]
fn a_command_outside_yap_shows_cards_without_an_opener() {
    let endpoint = start();

    endpoint.post("/open", serde_json::json!({ "path": endpoint.file("README.md") })).unwrap();
    endpoint.post("/terminal", serde_json::json!({})).unwrap();

    assert_eq!(endpoint.app.shown.lock().unwrap().openers, [None, None]);
}

#[test]
fn a_command_in_a_terminal_opens_any_file_in_that_terminals_window() {
    let endpoint = start();
    let (other, _) = endpoint.another_window();
    endpoint.app.terminals.lock().unwrap().insert(4, endpoint.window);

    endpoint.post("/open", serde_json::json!({ "path": other.path().join("lib/mod.rs"), "terminal": 4 })).unwrap();

    let expected = Show::Outside { path: other.path().join("lib/mod.rs") };
    assert_eq!(endpoint.shown(), vec![(endpoint.window, expected, None)]);
}

#[test]
fn a_command_elsewhere_opens_a_file_in_the_window_whose_workspace_holds_it() {
    let endpoint = start();
    let (other, in_other) = endpoint.another_window();
    endpoint.app.windows.used(endpoint.window);

    endpoint.post("/open", serde_json::json!({ "path": other.path().join("lib/mod.rs") })).unwrap();
    endpoint.post("/open", serde_json::json!({ "path": endpoint.file("README.md") })).unwrap();

    let windows: Vec<_> = endpoint.shown().into_iter().map(|(window, ..)| window).collect();
    assert_eq!(windows, [in_other, endpoint.window]);
}

#[test]
fn a_command_elsewhere_without_a_path_acts_on_the_window_used_last() {
    let endpoint = start();
    let (_other, in_other) = endpoint.another_window();

    endpoint.post("/terminal", serde_json::json!({})).unwrap();
    endpoint.app.windows.used(endpoint.window);
    endpoint.post("/terminal", serde_json::json!({})).unwrap();

    let windows: Vec<_> = endpoint.shown().into_iter().map(|(window, ..)| window).collect();
    assert_eq!(windows, [in_other, endpoint.window]);
}

#[test]
fn with_no_window_open_a_terminal_fails_saying_how_to_open_one() {
    let endpoint = start();
    endpoint.app.windows.closed(endpoint.window);

    let result = endpoint.post("/terminal", serde_json::json!({}));

    let Err(ClientError::Refused(message)) = result else { panic!("{result:?}") };
    assert_eq!(message, "No yap window is open: open a Workspace with `yap <folder>`.");
    assert!(endpoint.cards().is_empty());
}

#[test]
fn opening_a_workspace_with_no_window_open_opens_a_window() {
    let endpoint = start();
    endpoint.app.windows.closed(endpoint.window);

    endpoint.post("/workspace", serde_json::json!({ "path": endpoint.folder.path() })).unwrap();

    assert_eq!(endpoint.app.shown.lock().unwrap().made.len(), 1);
}

#[test]
fn opening_a_file_as_the_workspace_is_refused_naming_the_right_command() {
    let endpoint = start();

    let result = endpoint.post("/workspace", serde_json::json!({ "path": endpoint.file("README.md") }));

    let Err(ClientError::Refused(message)) = result else { panic!("{result:?}") };
    assert!(message.contains("show a file with `yap open "), "{message}");
}

#[test]
fn saving_the_workspace_writes_a_workspace_file() {
    let endpoint = start();
    let file = endpoint.folder.path().join("app.yap-workspace");

    endpoint.post("/save", serde_json::json!({ "path": file })).unwrap();
    let again = endpoint.post("/save", serde_json::json!({ "path": file }));

    assert_eq!(endpoint.app.windows.get(endpoint.window).unwrap().file(), Some(file));
    let Err(ClientError::Refused(message)) = again else { panic!("{again:?}") };
    assert!(message.contains("--force"), "{message}");
}

#[test]
fn a_terminal_runs_the_command_it_was_given() {
    let endpoint = start();

    endpoint.post("/terminal", serde_json::json!({ "run": "npm run dev" })).unwrap();

    assert_eq!(endpoint.cards(), vec![(Show::Terminal { run: Some("npm run dev".into()) }, None)]);
}

#[test]
fn a_wait_ends_with_your_reply_as_json() {
    let endpoint = start();
    let waiting = endpoint.post_waiting(
        "/open",
        serde_json::json!({ "path": endpoint.file("src/auth.rs"), "wait": true, "message": "Is this login flow what you want?", "terminal": 3 }),
    );
    let wait = endpoint.wait();
    assert_eq!((wait.terminal, wait.message.as_str()), (Some(3), "Is this login flow what you want?"));

    let references =
        vec![Reference { path: Some("src/auth.rs".into()), lines: Some("12-18".into()), quote: None, commit: None }];
    endpoint
        .waits
        .reply(wait.id, Reply::Reply { text: "retry belongs here, not in the caller".into(), references })
        .unwrap();

    assert_eq!(
        waiting.join().unwrap().unwrap(),
        r#"{"kind":"reply","text":"retry belongs here, not in the caller","references":[{"path":"src/auth.rs","lines":"12-18"}]}"#
    );
}

#[test]
fn a_wait_ends_with_done() {
    let endpoint = start();
    let waiting =
        endpoint.post_waiting("/open", serde_json::json!({ "path": endpoint.file("README.md"), "wait": true }));
    let wait = endpoint.wait();

    endpoint.waits.reply(wait.id, Reply::Done).unwrap();

    assert_eq!(waiting.join().unwrap().unwrap(), r#"{"kind":"done"}"#);
}

#[test]
fn closing_the_card_ends_the_wait() {
    let endpoint = start();
    let waiting =
        endpoint.post_waiting("/open", serde_json::json!({ "path": endpoint.file("README.md"), "wait": true }));
    let wait = endpoint.wait();

    endpoint.waits.close(wait.id).unwrap();

    assert_eq!(waiting.join().unwrap().unwrap(), "Closed: the user closed the Card without replying");
}

#[test]
fn the_waiting_agents_terminal_shows_it_blocked_until_you_reply() {
    let home = Home::new();
    let terminal = Arc::new(Running::start(&home.program(Program::new("/bin/sh"))));
    let endpoint = start_with(Some(Arc::clone(&terminal)));
    let waiting = endpoint.post_waiting(
        "/open",
        serde_json::json!({ "path": endpoint.file("README.md"), "wait": true, "message": "Good?", "terminal": 7 }),
    );
    let wait = endpoint.wait();
    let blocked =
        |running: &Running| running.session.overview().agent.is_some_and(|a| a.kind.as_deref() == Some("reply"));
    assert!(blocked(&terminal), "the Agent wasn't blocked while it waited");

    endpoint.waits.reply(wait.id, Reply::Done).unwrap();
    waiting.join().unwrap().unwrap();

    assert!(!blocked(&terminal), "the Agent stayed blocked after the Reply");
}

#[test]
fn yap_update_tells_the_app_which_version_it_installed() {
    let endpoint = start();

    let told = client::notify_updated(endpoint.port, "0.4.0");

    assert!(told.is_ok(), "{told:?}");
    let updated = endpoint.app.shown.lock().unwrap().updated.clone();
    assert_eq!(updated, ["0.4.0".parse::<Version>().unwrap()]);
}

#[test]
fn an_update_that_names_no_version_is_refused() {
    let endpoint = start();

    let told = client::notify_updated(endpoint.port, "latest");

    assert!(matches!(told, Err(ClientError::Refused(_))), "{told:?}");
    assert!(endpoint.app.shown.lock().unwrap().updated.is_empty());
}

#[test]
fn telling_an_app_that_is_not_running_fails_quietly_for_the_caller_to_ignore() {
    // A port where no app answers, held for the whole test: a port freed for it could be taken by
    // another test's endpoint, running in parallel, before the client connects.
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            drop(stream);
        }
    });

    let told = client::notify_updated(port, "0.4.0");

    assert!(told.is_err(), "{told:?}");
}

// ---------- Plugins (#14) ----------

/// A command waiting on a Plugin's Card, and what it has heard.
type PluginWait = (JoinHandle<Result<PluginEnd, ClientError>>, Arc<Mutex<Vec<PluginSignal>>>);

impl Endpoint {
    /// The Plugins' Cards the app was asked to show, once there is one.
    fn plugin_card(&self) -> (WindowId, PluginCard) {
        wait_until(|| !self.app.shown.lock().unwrap().plugin_cards.is_empty(), "no Plugin's Card was shown");
        self.app.shown.lock().unwrap().plugin_cards[0].clone()
    }

    /// Opens the echo Plugin waiting, on a thread of its own, and collects what it hears.
    fn open_plugin_waiting(&self, body: serde_json::Value) -> PluginWait {
        let heard = Arc::new(Mutex::new(Vec::new()));
        let (port, sink) = (self.port, Arc::clone(&heard));
        let waiting = std::thread::spawn(move || {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
            client::open_plugin(&mut stream, port, &body.to_string(), |signal| sink.lock().unwrap().push(signal))
        });
        (waiting, heard)
    }
}

#[test]
fn opening_a_plugin_shows_its_card_with_the_input_in_the_window_used_last() {
    let endpoint = start();

    let printed =
        endpoint.post("/plugin/open", serde_json::json!({ "name": "echo", "input": { "title": "Hello" } })).unwrap();

    assert_eq!(printed, "");
    let (window, card) = endpoint.plugin_card();
    assert_eq!(window, endpoint.window);
    assert_eq!((card.name.as_str(), card.input), ("echo", serde_json::json!({ "title": "Hello" })));
    assert!(card.page.contains("Content-Security-Policy") && card.page.contains("<h3 id=\"input\">"));
}

#[test]
fn a_plugin_without_input_is_opened_with_null() {
    let endpoint = start();

    endpoint.post("/plugin/open", serde_json::json!({ "name": "echo" })).unwrap();

    assert_eq!(endpoint.plugin_card().1.input, serde_json::Value::Null);
}

#[test]
fn a_plugin_opened_from_a_terminal_lands_in_that_terminals_window() {
    let endpoint = start();
    let (_other, other_window) = endpoint.another_window();
    endpoint.app.terminals.lock().unwrap().insert(3, endpoint.window);
    assert_ne!(other_window, endpoint.window);

    endpoint.post("/plugin/open", serde_json::json!({ "name": "echo", "terminal": 3 })).unwrap();

    assert_eq!(endpoint.plugin_card().0, endpoint.window);
}

#[test]
fn a_plugins_card_names_the_terminal_that_opened_it() {
    let endpoint = start();
    endpoint.app.terminals.lock().unwrap().insert(3, endpoint.window);

    endpoint.post("/plugin/open", serde_json::json!({ "name": "echo", "terminal": 3 })).unwrap();

    let (_, card) = endpoint.plugin_card();
    assert_eq!((card.opener, card.waited), (Some(3), false));
}

#[test]
fn a_plugins_card_says_a_command_waits_on_it() {
    let endpoint = start();

    let (waiting, _) = endpoint.open_plugin_waiting(serde_json::json!({ "name": "echo", "wait": true }));

    let (_, card) = endpoint.plugin_card();
    assert_eq!((card.opener, card.waited), (None, true));
    endpoint.app.plugins.close(card.id).unwrap();
    waiting.join().unwrap().unwrap();
}

#[test]
fn a_plugin_that_is_not_installed_or_has_a_bad_name_is_refused_and_shows_nothing() {
    let endpoint = start();

    for name in ["nope", "../echo", ""] {
        let result = endpoint.post("/plugin/open", serde_json::json!({ "name": name }));
        assert!(matches!(result, Err(ClientError::Refused(_))), "{name:?}: {result:?}");
    }
    let waiting = endpoint.post_waiting("/plugin/open", serde_json::json!({ "name": "nope", "wait": true }));
    assert!(matches!(waiting.join().unwrap(), Err(ClientError::Refused(_))));
    assert!(endpoint.app.shown.lock().unwrap().plugin_cards.is_empty());
}

#[test]
fn a_waiting_command_hears_the_plugins_messages_and_then_its_response() {
    let endpoint = start();
    let (waiting, heard) = endpoint.open_plugin_waiting(serde_json::json!({ "name": "echo", "wait": true }));
    let (_, card) = endpoint.plugin_card();

    endpoint.app.plugins.send(card.id, serde_json::json!({ "draft": 1 })).unwrap();
    endpoint.app.plugins.send(card.id, serde_json::json!({ "draft": 2 })).unwrap();
    endpoint.app.plugins.respond(card.id, serde_json::json!({ "answers": ["a"] })).unwrap();

    assert_eq!(waiting.join().unwrap().unwrap(), PluginEnd::Response(serde_json::json!({ "answers": ["a"] })));
    assert_eq!(
        *heard.lock().unwrap(),
        vec![
            PluginSignal::Opened(card.id),
            PluginSignal::Message(serde_json::json!({ "draft": 1 })),
            PluginSignal::Message(serde_json::json!({ "draft": 2 })),
        ]
    );
}

#[test]
fn a_waiting_command_on_a_card_with_a_prompt_bar_prints_your_reply_and_the_card_stays_open() {
    let endpoint = start();
    let (waiting, _heard) =
        endpoint.open_plugin_waiting(serde_json::json!({ "name": "note", "wait": true, "message": "Good?" }));
    let (_, card) = endpoint.plugin_card();
    let wait = card.wait.clone().expect("the Card's bar is a reply bar");
    assert!(card.prompt_bar);
    assert_eq!(wait.message, "Good?");

    let references = vec![Reference { path: None, lines: None, quote: Some("the note".into()), commit: None }];
    endpoint.waits.reply(wait.id, Reply::Reply { text: "yes".into(), references }).unwrap();

    let reply = serde_json::json!({ "kind": "reply", "text": "yes", "references": [{ "quote": "the note" }] });
    assert_eq!(waiting.join().unwrap().unwrap(), PluginEnd::Reply(reply));
    assert_eq!(endpoint.app.plugins.window_of(card.id), Some(endpoint.window));
    assert!(!endpoint.app.plugins.is_waiting(card.id));
}

#[test]
fn closing_a_card_with_a_prompt_bar_ends_the_wait_as_closed_and_the_reply_with_it() {
    let endpoint = start();
    let (waiting, _heard) = endpoint.open_plugin_waiting(serde_json::json!({ "name": "note", "wait": true }));
    let (_, card) = endpoint.plugin_card();

    endpoint.app.plugins.close(card.id).unwrap();

    assert_eq!(waiting.join().unwrap().unwrap(), PluginEnd::Closed);
    assert!(endpoint.waits.reply(card.wait.unwrap().id, Reply::Done).is_err());
}

#[test]
fn a_card_without_a_prompt_bar_takes_no_reply() {
    let endpoint = start();
    let (waiting, _heard) = endpoint.open_plugin_waiting(serde_json::json!({ "name": "echo", "wait": true }));
    let (_, card) = endpoint.plugin_card();

    assert_eq!((card.prompt_bar, card.wait), (false, None));
    endpoint.app.plugins.respond(card.id, serde_json::json!(null)).unwrap();
    waiting.join().unwrap().unwrap();
}

#[test]
fn closing_a_plugins_card_ends_the_wait_as_closed() {
    let endpoint = start();
    let (waiting, _heard) = endpoint.open_plugin_waiting(serde_json::json!({ "name": "echo", "wait": true }));
    let (_, card) = endpoint.plugin_card();

    endpoint.app.plugins.close(card.id).unwrap();

    assert_eq!(waiting.join().unwrap().unwrap(), PluginEnd::Closed);
}

#[test]
fn a_waiting_command_sends_the_plugin_messages() {
    let endpoint = start();
    let (waiting, _heard) = endpoint.open_plugin_waiting(serde_json::json!({ "name": "echo", "wait": true }));
    let (_, card) = endpoint.plugin_card();

    client::plugin_message(endpoint.port, card.id, &serde_json::json!({ "draft": "x" })).unwrap();

    assert_eq!(
        endpoint.app.shown.lock().unwrap().plugin_messages,
        vec![(card.id, serde_json::json!({ "draft": "x" }))]
    );
    endpoint.app.plugins.respond(card.id, serde_json::json!(null)).unwrap();
    waiting.join().unwrap().unwrap();
}

#[test]
fn a_message_for_a_card_no_command_waits_on_is_refused() {
    let endpoint = start();
    endpoint.post("/plugin/open", serde_json::json!({ "name": "echo" })).unwrap();
    let (_, card) = endpoint.plugin_card();

    let result = client::plugin_message(endpoint.port, card.id, &serde_json::json!(1));

    assert!(matches!(result, Err(ClientError::Refused(_))), "{result:?}");
    assert!(endpoint.app.shown.lock().unwrap().plugin_messages.is_empty());
}

#[test]
fn a_command_that_ends_first_closes_its_plugins_card() {
    let endpoint = start();
    let mut stream = TcpStream::connect(("127.0.0.1", endpoint.port)).unwrap();
    let body = serde_json::json!({ "name": "echo", "wait": true }).to_string();
    write!(
        stream,
        "POST /plugin/open HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        endpoint.port,
        body.len()
    )
    .unwrap();
    let (_, card) = endpoint.plugin_card();

    drop(stream);

    wait_until(|| endpoint.app.shown.lock().unwrap().plugin_closed == vec![card.id], "the Card stayed open");
}

#[test]
fn a_plugin_that_responds_to_a_card_nothing_waits_on_is_told_so() {
    let endpoint = start();
    endpoint.post("/plugin/open", serde_json::json!({ "name": "echo" })).unwrap();
    let (_, card) = endpoint.plugin_card();

    assert!(endpoint.app.plugins.respond(card.id, serde_json::json!(1)).is_err());
    assert!(endpoint.app.plugins.send(card.id, serde_json::json!(1)).is_err());
}

#[test]
fn the_agent_that_waits_on_a_plugins_card_shows_blocked_until_it_responds() {
    let home = Home::new();
    let terminal = Arc::new(Running::start(&home.program(Program::new("/bin/sh"))));
    let endpoint = start_with(Some(Arc::clone(&terminal)));
    let (waiting, _heard) = endpoint
        .open_plugin_waiting(serde_json::json!({ "name": "echo", "wait": true, "message": "Round 1", "terminal": 7 }));
    let (_, card) = endpoint.plugin_card();
    let blocked =
        |running: &Running| running.session.overview().agent.is_some_and(|a| a.kind.as_deref() == Some("reply"));
    assert!(blocked(&terminal), "the Agent wasn't blocked while it waited");

    endpoint.app.plugins.respond(card.id, serde_json::json!(null)).unwrap();
    waiting.join().unwrap().unwrap();

    wait_until(|| !blocked(&terminal), "the Agent stayed blocked after the response");
}

#[test]
fn an_opened_card_with_no_id_is_an_error_not_card_zero() {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 1024];
        let _ = stream.read(&mut request).unwrap();
        stream.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{\"kind\":\"opened\"}\n").unwrap();
    });
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let mut heard = Vec::new();

    let result = client::open_plugin(&mut stream, port, "{}", |signal| heard.push(signal));

    app.join().unwrap();
    assert!(matches!(result, Err(ClientError::Refused(_))), "{result:?}");
    assert!(heard.is_empty());
}

// ---------- Backends and `yap plugin send` (#31) ----------

#[test]
fn yap_plugin_send_hands_a_message_to_every_card_of_the_plugin_in_the_window() {
    let endpoint = start();
    endpoint.post("/plugin/open", serde_json::json!({ "name": "echo" })).unwrap();
    endpoint.post("/plugin/open", serde_json::json!({ "name": "echo" })).unwrap();
    wait_until(|| endpoint.app.shown.lock().unwrap().plugin_cards.len() == 2, "two Cards weren't shown");

    let printed = endpoint.post("/plugin/send", serde_json::json!({ "to": "echo", "message": "refresh" })).unwrap();

    assert_eq!(printed, "");
    let ids: Vec<u64> = endpoint.app.shown.lock().unwrap().plugin_cards.iter().map(|(_, c)| c.id).collect();
    let sent = endpoint.app.shown.lock().unwrap().plugin_messages.clone();
    assert_eq!(sent, ids.iter().map(|id| (*id, serde_json::json!("refresh"))).collect::<Vec<_>>());
}

#[test]
fn yap_plugin_send_to_one_card_names_its_id() {
    let endpoint = start();
    endpoint.post("/plugin/open", serde_json::json!({ "name": "echo" })).unwrap();
    let (_, card) = endpoint.plugin_card();

    endpoint.post("/plugin/send", serde_json::json!({ "to": card.id.to_string(), "message": { "n": 1 } })).unwrap();

    assert_eq!(endpoint.app.shown.lock().unwrap().plugin_messages, vec![(card.id, serde_json::json!({ "n": 1 }))]);
}

#[test]
fn yap_plugin_send_with_no_card_open_is_refused_saying_so() {
    let endpoint = start();

    let result = endpoint.post("/plugin/send", serde_json::json!({ "to": "echo", "message": 1 }));

    assert!(matches!(&result, Err(ClientError::Refused(m)) if m.contains("no Card of the Plugin echo")), "{result:?}");
}

#[test]
fn a_card_of_a_plugin_with_a_backend_comes_back_with_the_layout_and_one_without_doesnt() {
    let endpoint = start();
    let relay = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/relay");
    endpoint.app.plugins.install(&relay, |_| true).unwrap();

    endpoint.post("/plugin/open", serde_json::json!({ "name": "relay" })).unwrap();
    endpoint.post("/plugin/open", serde_json::json!({ "name": "echo" })).unwrap();

    wait_until(|| endpoint.app.shown.lock().unwrap().plugin_cards.len() == 2, "two Cards weren't shown");
    let cards = endpoint.app.shown.lock().unwrap().plugin_cards.clone();
    let comes_back: Vec<_> = cards.iter().map(|(_, c)| (c.name.as_str(), c.comes_back)).collect();
    assert_eq!(comes_back, [("relay", true), ("echo", false)]);
}
