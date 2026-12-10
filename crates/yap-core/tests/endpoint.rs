//! Seam B: the CLI's endpoint over real HTTP on `127.0.0.1`, driven by the client the CLI uses,
//! with a fake app (`App`) that records what it was asked to show.

mod common;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use common::Folder;
use common::session::{Home, Running, wait_until};
use yap_core::client::{self, ClientError};
use yap_core::server::{App, Server, Show, Wait};
use yap_core::update::Version;
use yap_core::{OpenWorkspace, Program, Reference, Reply, ReplyWait, Waits};

#[derive(Default)]
struct Shown {
    cards: Vec<(Show, Option<Wait>)>,
    focused: usize,
    waiting: Vec<(u32, String)>,
    updated: Vec<Version>,
}

struct FakeApp {
    open: Arc<OpenWorkspace>,
    shown: Mutex<Shown>,
    /// The Session standing in for Terminal 7.
    terminal: Option<Arc<Running>>,
}

impl App for FakeApp {
    fn open(&self) -> Arc<OpenWorkspace> {
        Arc::clone(&self.open)
    }

    fn show(&self, card: Show, wait: Option<Wait>) {
        self.shown.lock().unwrap().cards.push((card, wait));
    }

    fn focus(&self) {
        self.shown.lock().unwrap().focused += 1;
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
}

fn start() -> Endpoint {
    start_with(None)
}

fn start_with(terminal: Option<Arc<Running>>) -> Endpoint {
    let folder = Folder::repo(&[("src/auth.rs", "fn login() {}\n"), ("README.md", "# hi\n")]);
    let server = Server::bind(0).unwrap();
    let port = server.port();
    let app = Arc::new(FakeApp {
        open: OpenWorkspace::open(folder.path(), None).unwrap(),
        shown: Mutex::default(),
        terminal,
    });
    let waits = Arc::new(Waits::new());
    let (a, w) = (Arc::clone(&app), Arc::clone(&waits));
    std::thread::spawn(move || server.serve(a, w));
    Endpoint { port, app, waits, folder }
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
        self.app.shown.lock().unwrap().cards.clone()
    }

    /// The wait the app was handed, once it has been.
    fn wait(&self) -> Wait {
        wait_until(|| self.cards().iter().any(|(_, w)| w.is_some()), "nothing waited");
        self.cards().into_iter().find_map(|(_, w)| w).unwrap()
    }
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
fn opening_a_file_outside_the_workspace_is_refused() {
    let endpoint = start();
    let elsewhere = Folder::new();
    elsewhere.write("notes.md", "hi");

    let result = endpoint.post("/open", serde_json::json!({ "path": elsewhere.path().join("notes.md") }));

    let Err(ClientError::Refused(message)) = result else { panic!("{result:?}") };
    assert!(message.contains("outside the Workspace"), "{message}");
    assert!(endpoint.cards().is_empty());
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

    assert_eq!(endpoint.app.shown.lock().unwrap().focused, 1);
}

#[test]
fn opening_another_workspace_is_refused_while_one_is_open() {
    let endpoint = start();
    let other = Folder::new();
    other.write("app.yap-workspace", &format!("{{ \"folders\": [{{ \"path\": {:?} }}] }}", endpoint.folder.path()));

    for path in [other.path().to_path_buf(), other.path().join("app.yap-workspace")] {
        let result = endpoint.post("/workspace", serde_json::json!({ "path": path }));

        let Err(ClientError::Refused(message)) = result else { panic!("{result:?}") };
        assert!(message.contains("another Workspace"), "{message}");
    }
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

    assert_eq!(endpoint.app.open.file(), Some(file));
    let Err(ClientError::Refused(message)) = again else { panic!("{again:?}") };
    assert!(message.contains("--force"), "{message}");
}

#[test]
fn the_history_opens_narrowed_to_a_file_with_a_commit_selected() {
    let endpoint = start();
    let head = String::from_utf8(
        std::process::Command::new("git")
            .arg("-C")
            .arg(endpoint.folder.path())
            .args(["rev-parse", "HEAD"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();

    endpoint
        .post("/history", serde_json::json!({ "path": endpoint.file("src/auth.rs"), "commit": &head[..7] }))
        .unwrap();

    let expected = Show::History {
        root: endpoint.folder.path().into(),
        path: Some("src/auth.rs".into()),
        commit: Some(head.trim().to_owned()),
    };
    assert_eq!(endpoint.cards(), vec![(expected, None)]);
}

#[test]
fn the_history_refuses_a_commit_that_doesnt_exist() {
    let endpoint = start();

    let result = endpoint.post("/history", serde_json::json!({ "commit": "deadbeef" }));

    let Err(ClientError::Refused(message)) = result else { panic!("{result:?}") };
    assert!(message.contains("deadbeef isn't a commit"), "{message}");
}

#[test]
fn the_history_without_a_path_is_the_checkouts_it_was_asked_from() {
    let endpoint = start();
    let worktree = Folder::new();
    let dir = worktree.path().join("fix");
    endpoint.folder.git(&["worktree", "add", "-q", dir.to_str().unwrap()]);

    endpoint.post("/history", serde_json::json!({ "dir": dir.join("src") })).unwrap();
    endpoint.post("/history", serde_json::json!({ "dir": "/" })).unwrap();

    let roots: Vec<_> = endpoint
        .cards()
        .into_iter()
        .map(|(card, _)| match card {
            Show::History { root, path: None, commit: None } => root,
            card => panic!("{card:?}"),
        })
        .collect();
    assert_eq!(roots, [dir, endpoint.folder.path().to_path_buf()]);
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
    let waiting = endpoint.post_waiting("/history", serde_json::json!({ "wait": true }));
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
    // A port nothing listens on: a plain listener closes at once, where tiny_http's accept thread
    // keeps a dropped server's socket open on Linux until it has accepted one more connection.
    let port = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();

    let told = client::notify_updated(port, "0.4.0");

    assert!(matches!(told, Err(ClientError::Lost(_))), "{told:?}");
}
