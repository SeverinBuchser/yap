//! Seam C: the CLI contract (what `yap` prints, its exit codes, and that `--wait` blocks until you
//! reply), running the real binary against the core endpoint on a test port (`YAP_PORT`) with a
//! fake app standing in for the window.

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use yap_core::server::{App, Server, Show, Wait};
use yap_core::update::Version;
use yap_core::{Reference, Reply, ReplyWait, Store, Waits, WindowId, Windows};

const YAP: &str = env!("CARGO_BIN_EXE_yap");

/// How long a test waits for the CLI before it fails.
const TIMEOUT: Duration = Duration::from_secs(10);

struct FakeApp {
    windows: Windows,
    shown: Mutex<Vec<(Show, Option<Wait>)>>,
    /// The Terminals the commands said they run in.
    terminals: Mutex<Vec<u32>>,
    /// Where it keeps what the windows remember.
    _data: Repo,
}

impl App for FakeApp {
    fn windows(&self) -> &Windows {
        &self.windows
    }

    fn terminal_window(&self, terminal: u32) -> Option<WindowId> {
        self.terminals.lock().unwrap().push(terminal);
        None
    }

    fn home(&self) -> Option<PathBuf> {
        None
    }

    fn open_window(&self, _window: WindowId) {}

    fn show(&self, _window: WindowId, card: Show, wait: Option<Wait>) {
        self.shown.lock().unwrap().push((card, wait));
    }

    fn focus(&self, _window: WindowId) {}

    fn waiting(&self, _terminal: u32, _message: &str) -> Option<ReplyWait> {
        None
    }

    fn update_installed(&self, _version: Version) {}
}

/// A git repository in the temp folder, removed when dropped.
struct Repo(PathBuf);

impl Repo {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "yap-cli-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(path.join("src")).unwrap();
        let path = path.canonicalize().unwrap();
        std::fs::write(path.join("src/auth.rs"), "fn login() {}\n").unwrap();
        let git =
            |args: &[&str]| assert!(Command::new("git").arg("-C").arg(&path).args(args).status().unwrap().success());
        git(&["init", "-q"]);
        git(&["add", "-A"]);
        git(&[
            "-c",
            "user.name=yap",
            "-c",
            "user.email=yap@example.com",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "first",
        ]);
        Self(path)
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Running {
    port: u16,
    app: Arc<FakeApp>,
    waits: Arc<Waits>,
    repo: Repo,
}

fn start() -> Running {
    let repo = Repo::new();
    let data = Repo::new();
    let windows = Windows::new(None, Store::new(data.0.join("yap")));
    windows.open(&repo.0).unwrap();
    let app = Arc::new(FakeApp { windows, shown: Mutex::default(), terminals: Mutex::default(), _data: data });
    let server = Server::bind(0).unwrap();
    let port = server.port();
    let waits = Arc::new(Waits::new());
    let (a, w) = (Arc::clone(&app), Arc::clone(&waits));
    std::thread::spawn(move || server.serve(a, w));
    Running { port, app, waits, repo }
}

/// `yap` with `args`, run in `dir`, talking to the app on `port`.
fn yap(port: u16, dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(YAP);
    command
        .args(args)
        .current_dir(dir)
        .env("YAP_PORT", port.to_string())
        .env_remove("YAP_TERMINAL")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

impl Running {
    fn shown(&self) -> Vec<(Show, Option<Wait>)> {
        self.app.shown.lock().unwrap().clone()
    }

    /// The wait the app was handed, once it has been.
    fn wait(&self) -> Wait {
        let start = Instant::now();
        loop {
            if let Some(wait) = self.shown().into_iter().find_map(|(_, w)| w) {
                return wait;
            }
            assert!(start.elapsed() < TIMEOUT, "nothing waited");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

#[test]
fn version_prints_the_crate_version() {
    let dir = std::env::temp_dir();

    let out = yap(0, &dir, &["--version"]).output().unwrap();

    assert!(out.status.success());
    assert_eq!(stdout(&out), format!("yap {}\n", env!("CARGO_PKG_VERSION")));
}

#[test]
fn open_shows_a_file_named_from_the_working_directory_and_prints_nothing() {
    let running = start();

    let output = yap(running.port, &running.repo.0.join("src"), &["open", "auth.rs"]).output().unwrap();

    assert_eq!((output.status.code(), stdout(&output).as_str()), (Some(0), ""), "{}", stderr(&output));
    assert_eq!(running.shown(), vec![(Show::File { root: running.repo.0.clone(), path: "src/auth.rs".into() }, None)]);
}

#[test]
fn open_shows_a_file_outside_the_workspace_by_its_full_path() {
    let running = start();
    let elsewhere = Repo::new();

    let output = yap(running.port, &elsewhere.0, &["open", "src/auth.rs"]).output().unwrap();

    assert_eq!((output.status.code(), stdout(&output).as_str()), (Some(0), ""), "{}", stderr(&output));
    assert_eq!(running.shown(), vec![(Show::Outside { path: elsewhere.0.join("src/auth.rs") }, None)]);
}

#[test]
fn open_with_wait_blocks_until_you_reply_and_prints_the_reply() {
    let running = start();
    let child = yap(
        running.port,
        &running.repo.0,
        &["open", "src/auth.rs", "--wait", "--message", "Is this login flow what you want?"],
    )
    .env("YAP_TERMINAL", "2")
    .spawn()
    .unwrap();
    let wait = running.wait();
    assert_eq!((wait.terminal, wait.message.as_str()), (Some(2), "Is this login flow what you want?"));

    let references =
        vec![Reference { path: Some("src/auth.rs".into()), lines: Some("12-18".into()), quote: None, commit: None }];
    running
        .waits
        .reply(wait.id, Reply::Reply { text: "retry belongs here, not in the caller".into(), references })
        .unwrap();
    let output = child.wait_with_output().unwrap();

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "{\"kind\":\"reply\",\"text\":\"retry belongs here, not in the caller\",\"references\":[{\"path\":\"src/auth.rs\",\"lines\":\"12-18\"}]}\n"
    );
}

#[test]
fn a_wait_whose_card_you_close_prints_closed_and_exits_0() {
    let running = start();
    let child = yap(running.port, &running.repo.0, &["history", "--wait"]).spawn().unwrap();
    let wait = running.wait();

    running.waits.close(wait.id).unwrap();
    let output = child.wait_with_output().unwrap();

    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).starts_with("Closed: "), "{}", stdout(&output));
}

#[test]
fn history_takes_a_file_and_a_commit() {
    let running = start();

    let output = yap(running.port, &running.repo.0, &["history", "src/auth.rs", "--commit", "HEAD"]).output().unwrap();

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let shown = running.shown();
    let [(Show::History { path, commit, .. }, None)] = shown.as_slice() else { panic!("{shown:?}") };
    assert_eq!(path.as_deref(), Some("src/auth.rs"));
    assert_eq!(commit.as_ref().map(String::len), Some(40));
}

#[test]
fn terminal_runs_the_command_it_is_given() {
    let running = start();

    let output = yap(running.port, &running.repo.0, &["terminal", "--run", "npm run dev"]).output().unwrap();

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(running.shown(), vec![(Show::Terminal { run: Some("npm run dev".into()) }, None)]);
}

#[test]
fn a_command_run_in_a_yap_terminal_says_which_one() {
    let running = start();

    for args in [&["terminal"][..], &["history"], &["open", "src/auth.rs"]] {
        let output = yap(running.port, &running.repo.0, args).env("YAP_TERMINAL", "5").output().unwrap();
        assert_eq!(output.status.code(), Some(0), "yap {args:?}: {}", stderr(&output));
    }

    assert_eq!(*running.app.terminals.lock().unwrap(), [5, 5, 5]);
}

/// A port nothing listens on.
fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

#[test]
fn a_folder_or_a_workspace_file_is_opened_as_the_workspace() {
    let running = start();
    std::fs::write(running.repo.0.join("other.yap-workspace"), r#"{ "folders": [{ "path": "src" }] }"#).unwrap();

    let same = yap(running.port, &running.repo.0, &["src"]).output().unwrap();
    let other = yap(running.port, &running.repo.0, &["other.yap-workspace"]).output().unwrap();
    let file = yap(running.port, &running.repo.0, &["src/auth.rs"]).output().unwrap();

    assert_eq!(same.status.code(), Some(0), "{}", stderr(&same));
    assert_eq!(other.status.code(), Some(0), "{}", stderr(&other));
    assert_eq!(file.status.code(), Some(1));
    assert!(stderr(&file).contains("yap open"), "{}", stderr(&file));
}

#[test]
fn save_writes_a_workspace_file_named_from_the_working_directory() {
    let running = start();
    let save = |args: &[&str]| yap(running.port, &running.repo.0, args).output().unwrap().status.code();

    let codes = [
        save(&["save", "app.yap-workspace"]),
        save(&["save", "app.yap-workspace"]),
        save(&["save", "app.yap-workspace", "--force"]),
        save(&["save", "app.json"]),
    ];

    assert_eq!(codes, [Some(0), Some(1), Some(0), Some(1)]);
    assert!(running.repo.0.join("app.yap-workspace").is_file());
}

#[test]
fn what_cant_be_shown_doesnt_start_yap() {
    let (here, elsewhere) = (Repo::new(), Repo::new());
    std::fs::write(here.0.join("bad.yap-workspace"), "{").unwrap();
    let outside = elsewhere.0.join("src/auth.rs");

    for (args, why) in [
        (&["open", "src"][..], "open it as the Workspace with `yap "),
        (&["open", "missing.rs"], "there's no file"),
        (&["open", "/dev/null"], "device"),
        (&["history", outside.to_str().unwrap()], "outside the Workspace"),
        (&["bad.yap-workspace"], "isn't valid JSON"),
        (&["gone.yap-workspace"], "there's nothing at"),
        (&["src/auth.rs"], "show a file with `yap open "),
        (&["save", "app.yap-workspace"], "yap isn't running"),
    ] {
        let output = yap(free_port(), &here.0, args).output().unwrap();
        assert_eq!(output.status.code(), Some(1), "yap {args:?}");
        assert!(stderr(&output).contains(why), "yap {args:?}: {}", stderr(&output));
    }
}

#[test]
fn bad_arguments_exit_2_without_reaching_the_app() {
    let running = start();

    for args in [
        &["open"][..],
        &["open", "a", "b"],
        &["frobnicate"],
        &["open", "src/auth.rs", "--message", "hi"],
        &["terminal", "--wait"],
    ] {
        let output = yap(running.port, &running.repo.0, args).output().unwrap();
        assert_eq!(output.status.code(), Some(2), "yap {args:?}: {}", stderr(&output));
    }

    assert!(running.shown().is_empty());
}

#[test]
fn help_lists_the_commands() {
    let output = yap(1, Path::new("/"), &["help"]).output().unwrap();

    assert_eq!(output.status.code(), Some(0));
    for command in ["yap save", "yap open", "yap history", "yap terminal", "yap agent-help"] {
        assert!(stdout(&output).contains(command), "help doesn't list {command}");
    }
}

#[test]
fn agent_help_prints_the_yap_skill() {
    let output = yap(1, Path::new("/"), &["agent-help"]).output().unwrap();

    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).starts_with("---\nname: yap\n"), "{}", stdout(&output));
}

#[test]
fn a_wait_fails_when_the_app_quits_before_you_reply() {
    // An app that takes the request and quits without answering.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 4096];
        let _ = std::io::Read::read(&mut stream, &mut request);
        drop(stream);
    });
    let repo = Repo::new();

    let output = yap(port, &repo.0, &["open", "src/auth.rs", "--wait"]).output().unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("quit"), "{}", stderr(&output));
}

#[test]
fn update_in_a_dev_build_says_it_is_a_dev_build_and_changes_nothing() {
    let running = start();

    let output = yap(running.port, &running.repo.0, &["update"]).output().unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("dev build"), "{}", stderr(&output));
    assert!(stdout(&output).is_empty(), "{}", stdout(&output));
}

#[test]
fn update_takes_no_arguments() {
    let running = start();

    let output = yap(running.port, &running.repo.0, &["update", "now"]).output().unwrap();

    assert_eq!(output.status.code(), Some(2));
}
