//! Seam C: the CLI contract (what `yap` prints, its exit codes, and that `--wait` blocks until you
//! reply), running the real binary against the core endpoint on a test port (`YAP_PORT`) with a
//! fake app standing in for the window.

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use yap_core::server::{App, PluginCard, Server, Show, Wait};
use yap_core::update::Version;
use yap_core::{Plugins, Reference, Reply, ReplyWait, Store, Waits, WindowId, Windows, data_folder};

const YAP: &str = env!("CARGO_BIN_EXE_yap");

/// How long a test waits for the CLI before it fails.
const TIMEOUT: Duration = Duration::from_secs(10);

struct FakeApp {
    windows: Windows,
    shown: Mutex<Vec<(Show, Option<Wait>)>>,
    /// The Opener of each Card in `shown`.
    openers: Mutex<Vec<Option<u32>>>,
    /// The windows the app brought to the front.
    focused: Mutex<Vec<WindowId>>,
    /// The Terminals the commands said they run in.
    terminals: Mutex<Vec<u32>>,
    /// Where it keeps what the windows remember, and, as yap's data folder, its Plugins.
    data: Repo,
    plugins: Plugins,
    plugin_cards: Mutex<Vec<PluginCard>>,
    /// What commands sent to Plugins, and the Plugins' Cards the app closed.
    plugin_messages: Mutex<Vec<(u64, serde_json::Value)>>,
    plugin_closed: Mutex<Vec<u64>>,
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

    fn show(&self, _window: WindowId, card: Show, opener: Option<u32>, wait: Option<Wait>) {
        self.shown.lock().unwrap().push((card, wait));
        self.openers.lock().unwrap().push(opener);
    }

    fn focus(&self, window: WindowId) {
        self.focused.lock().unwrap().push(window);
    }

    fn plugins(&self) -> &Plugins {
        &self.plugins
    }

    fn open_plugin(&self, _window: WindowId, card: PluginCard) {
        self.plugin_cards.lock().unwrap().push(card);
    }

    fn plugin_message(&self, id: u64, message: serde_json::Value) {
        self.plugin_messages.lock().unwrap().push((id, message));
    }

    fn close_plugin(&self, id: u64) {
        self.plugin_closed.lock().unwrap().push(id);
    }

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

/// The Plugin in the core's `tests/fixtures/echo`, which uses the whole interface.
fn echo_plugin() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../yap-core/tests/fixtures/echo")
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
    // The commands find yap's data folder from the environment `yap_in` gives them.
    let folder = data_folder(true, |key| data_env(&data.0, key)).unwrap();
    let app = Arc::new(FakeApp {
        windows,
        shown: Mutex::default(),
        openers: Mutex::default(),
        focused: Mutex::default(),
        terminals: Mutex::default(),
        plugins: Plugins::in_data_folder(&folder),
        plugin_cards: Mutex::default(),
        plugin_messages: Mutex::default(),
        plugin_closed: Mutex::default(),
        data,
    });
    let server = Server::bind(0).unwrap();
    let port = server.port();
    let waits = Arc::new(Waits::new());
    let (a, w) = (Arc::clone(&app), Arc::clone(&waits));
    std::thread::spawn(move || server.serve(a, w));
    Running { port, app, waits, repo }
}

/// What a command run with `yap_in` sees of the environment that decides yap's data folder.
fn data_env(home: &Path, key: &str) -> Option<String> {
    match key {
        "HOME" => Some(home.to_string_lossy().into_owned()),
        "XDG_STATE_HOME" => Some(home.join("state").to_string_lossy().into_owned()),
        _ => None,
    }
}

/// `yap` with `args`, as `yap` is, but with `home` as the home folder, so yap's data folder, where
/// Plugins are installed, is in it.
fn yap_in(home: &Path, port: u16, dir: &Path, args: &[&str]) -> Command {
    let mut command = yap(port, dir, args);
    command.env("HOME", home).env("XDG_STATE_HOME", home.join("state"));
    command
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

/// The exit code of `command`, which would start the whole app if it didn't hand over to the one that
/// runs: killed and failed when it takes longer than `TIMEOUT`.
fn exit_code(mut command: Command) -> Option<i32> {
    let mut child = command.spawn().unwrap();
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status.code();
        }
        if start.elapsed() > TIMEOUT {
            child.kill().unwrap();
            panic!("yap didn't exit: it started a second app");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn yap_without_arguments_while_the_app_runs_opens_its_folder_there_and_exits() {
    let running = start();
    let elsewhere = Repo::new();

    let code = exit_code(yap(running.port, &elsewhere.0, &[]));

    assert_eq!(code, Some(0));
    assert_eq!(running.app.windows.ids().len(), 2);
}

#[test]
fn yap_without_arguments_in_a_folder_the_app_has_open_brings_that_window_forward() {
    let running = start();

    let code = exit_code(yap(running.port, &running.repo.0, &[]));

    assert_eq!(code, Some(0));
    let front = running.app.windows.front().unwrap();
    assert_eq!((running.app.windows.ids().len(), running.app.focused.lock().unwrap().clone()), (1, vec![front]));
}

#[test]
fn a_launchers_last_flag_while_the_app_runs_brings_its_window_forward_and_exits() {
    let running = start();

    let code = exit_code(yap(running.port, &running.repo.0, &["--last"]));

    assert_eq!(code, Some(0));
    assert_eq!(running.app.focused.lock().unwrap().len(), 1);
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
        vec![Reference { path: Some("src/auth.rs".into()), lines: Some("12-18".into()), ..Reference::default() }];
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
    let child = yap(running.port, &running.repo.0, &["open", "src/auth.rs", "--wait"]).spawn().unwrap();
    let wait = running.wait();

    running.waits.close(wait.id).unwrap();
    let output = child.wait_with_output().unwrap();

    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).starts_with("Closed: "), "{}", stdout(&output));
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

    for args in [&["terminal"][..], &["open", "src/auth.rs"], &["terminal", "--run", "ls"]] {
        let output = yap(running.port, &running.repo.0, args).env("YAP_TERMINAL", "5").output().unwrap();
        assert_eq!(output.status.code(), Some(0), "yap {args:?}: {}", stderr(&output));
    }

    assert_eq!(*running.app.terminals.lock().unwrap(), [5, 5, 5]);
}

#[test]
fn what_a_command_in_a_yap_terminal_opens_is_opened_from_that_terminal() {
    let running = start();
    running.install_echo();

    let codes: Vec<_> = [&["terminal"][..], &["open", "src/auth.rs"], &["plugin", "open", "echo"]]
        .into_iter()
        .map(|args| running.plugin_command(args).env("YAP_TERMINAL", "5").status().unwrap().code())
        .collect();

    assert_eq!(codes, [Some(0); 3]);
    assert_eq!(*running.app.openers.lock().unwrap(), [Some(5), Some(5)]);
    assert_eq!(running.plugin_card().opener, Some(5));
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
    let here = Repo::new();
    std::fs::write(here.0.join("bad.yap-workspace"), "{").unwrap();

    for (args, why) in [
        (&["open", "src"][..], "open it as the Workspace with `yap "),
        (&["open", "missing.rs"], "there's no file"),
        (&["open", "/dev/null"], "device"),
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
        &["plugin"],
        &["plugin", "open"],
        &["plugin", "open", "echo", "a", "b"],
        &["plugin", "open", "echo", "--messages"],
        &["plugin", "frobnicate"],
        &["plugin", "install"],
        &["plugin", "uninstall", "a", "b"],
        &["plugin", "list", "x"],
        &["open", "src/auth.rs", "--messages"],
        &["history"],
        &["open", "src/auth.rs", "--input", "{}"],
        &["plugin", "open", "echo", "round.json", "--input", "{}"],
        &["plugin", "open", "echo", "--input", "not json"],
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
    for command in [
        "yap save",
        "yap open",
        "yap terminal",
        "yap agent-help",
        "yap plugin install",
        "yap plugin uninstall",
        "yap plugin list",
        "yap plugin open",
    ] {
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
fn agent_help_covers_every_command_and_option_help_lists() {
    let help = stdout(&yap(1, Path::new("/"), &["help"]).output().unwrap());
    let skill = stdout(&yap(1, Path::new("/"), &["agent-help"]).output().unwrap());

    // Each usage line is `yap <words> <syntax>`, then its description after a run of spaces; the
    // usage block ends at the first blank line, before the notes and their examples.
    let usages = help
        .lines()
        .take_while(|line| !line.trim().is_empty())
        .map(|line| line.trim_start().trim_start_matches("usage:").trim_start())
        .filter(|line| line.starts_with("yap "))
        .map(|line| line.split("  ").next().unwrap_or(line));
    for usage in usages {
        let words: Vec<_> = usage
            .split_whitespace()
            .take_while(|word| word.chars().all(|c| c.is_ascii_lowercase() || c == '-') && !word.starts_with('-'))
            .collect();
        let command = words.join(" ");
        assert!(skill.contains(&format!("`{command}")), "the yap skill doesn't cover `{command}`");
        let options = usage.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).filter(|w| w.starts_with("--"));
        for option in options {
            assert!(skill.contains(option), "the yap skill doesn't cover {option} of `{usage}`");
        }
    }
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

// ---------- Plugins (#14) ----------

impl Running {
    /// The Plugin's Card the app was asked to show, once it was.
    fn plugin_card(&self) -> PluginCard {
        let start = Instant::now();
        loop {
            if let Some(card) = self.app.plugin_cards.lock().unwrap().first() {
                return card.clone();
            }
            assert!(start.elapsed() < TIMEOUT, "no Plugin's Card was shown");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// A command in `repo` as `yap_in` makes it, with the echo Plugin installed.
    fn plugin_command(&self, args: &[&str]) -> Command {
        yap_in(&self.app.data.0, self.port, &self.repo.0, args)
    }

    fn install_echo(&self) {
        let output = self.plugin_command(&["plugin", "install", echo_plugin().to_str().unwrap()]).output().unwrap();
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    }
}

#[test]
fn plugins_are_installed_listed_updated_and_uninstalled() {
    let running = start();
    let run = |args: &[&str]| running.plugin_command(args).output().unwrap();
    let folder = echo_plugin();

    let installed = run(&["plugin", "install", folder.to_str().unwrap()]);
    let again = run(&["plugin", "install", folder.to_str().unwrap()]);
    let listed = run(&["plugin", "list"]);
    let removed = run(&["plugin", "uninstall", "echo"]);
    let none = run(&["plugin", "list"]);
    let unknown = run(&["plugin", "uninstall", "echo"]);

    assert_eq!(stdout(&installed), "installed the Plugin echo\n");
    assert_eq!(stdout(&again), "updated the Plugin echo\n");
    assert_eq!(
        stdout(&listed),
        "docker  (built in; Backend: yap backend docker)\necho\nhistory  (built in; Backend: yap backend history)\nissues  (built in; Backend: yap backend issues)\n"
    );
    assert_eq!(stdout(&removed), "uninstalled the Plugin echo\n");
    assert_eq!(
        (stdout(&none).as_str(), unknown.status.code()),
        (
            "docker  (built in; Backend: yap backend docker)\nhistory  (built in; Backend: yap backend history)\nissues  (built in; Backend: yap backend issues)\n",
            Some(1)
        )
    );
    assert!(stderr(&unknown).contains("no Plugin echo is installed"), "{}", stderr(&unknown));
}

/// A Plugin `name` declaring one setting, written into `folder`.
fn write_plugin_with_a_setting(folder: &Path, name: &str) {
    let manifest = format!(
        r#"{{"name":"{name}","interface":1,"settings":{{"on":{{"type":"boolean","default":true,"title":"T","description":"D"}}}}}}"#
    );
    std::fs::create_dir_all(folder).unwrap();
    std::fs::write(folder.join("plugin.json"), manifest).unwrap();
    std::fs::write(folder.join("index.html"), "<p></p>").unwrap();
    std::fs::write(folder.join("plugin.js"), "1").unwrap();
}

#[test]
fn a_plugin_named_as_one_of_yaps_settings_is_refused_saying_so() {
    let running = start();
    let source = Repo::new();
    write_plugin_with_a_setting(&source.0, "theme");

    let output = running.plugin_command(&["plugin", "install", source.0.to_str().unwrap()]).output().unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("a Plugin can't be named theme"), "{}", stderr(&output));
}

#[test]
fn list_says_which_plugins_settings_are_ignored() {
    let running = start();
    // Installed before yap had a Setting of that name.
    let data = data_folder(true, |key| data_env(&running.app.data.0, key)).unwrap();
    write_plugin_with_a_setting(&data.join("plugins/zoom"), "zoom");

    let listed = running.plugin_command(&["plugin", "list"]).output().unwrap();

    let said = "zoom  (its Settings are ignored: zoom is a Setting of yap's)\n";
    assert!(stdout(&listed).contains(said), "{}", stdout(&listed));
}

#[test]
fn a_plugin_for_another_interface_is_refused_saying_so() {
    let running = start();
    let newer = Repo::new();
    std::fs::write(newer.0.join("plugin.json"), r#"{"name":"newer","interface":99}"#).unwrap();
    std::fs::write(newer.0.join("index.html"), "<p></p>").unwrap();
    std::fs::write(newer.0.join("plugin.js"), "1").unwrap();

    let output = running.plugin_command(&["plugin", "install", newer.0.to_str().unwrap()]).output().unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("interface 99"), "{}", stderr(&output));
    assert!(!stdout(&running.plugin_command(&["plugin", "list"]).output().unwrap()).contains("newer"));
}

#[test]
fn open_shows_the_plugins_card_with_the_files_json_as_input_and_prints_nothing() {
    let running = start();
    running.install_echo();
    std::fs::write(running.repo.0.join("round.json"), r#"{"title":"Round 1","questions":[1,2]}"#).unwrap();

    let output = running.plugin_command(&["plugin", "open", "echo", "round.json"]).output().unwrap();

    assert_eq!((output.status.code(), stdout(&output)), (Some(0), String::new()), "{}", stderr(&output));
    let card = running.plugin_card();
    assert_eq!((card.name.as_str(), card.input), ("echo", serde_json::json!({"title":"Round 1","questions":[1,2]})));
}

#[test]
fn open_takes_the_cards_input_as_json_on_the_command_line() {
    let running = start();
    running.install_echo();

    let output =
        running.plugin_command(&["plugin", "open", "echo", "--input", r#"{"path":"src/auth.rs"}"#]).output().unwrap();

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(running.plugin_card().input, serde_json::json!({ "path": "src/auth.rs" }));
}

#[test]
fn open_with_wait_on_a_card_with_a_prompt_bar_prints_your_reply() {
    let running = start();
    let note = Path::new(env!("CARGO_MANIFEST_DIR")).join("../yap-core/tests/fixtures/note");
    let installed = running.plugin_command(&["plugin", "install", note.to_str().unwrap()]).output().unwrap();
    assert_eq!(installed.status.code(), Some(0), "{}", stderr(&installed));
    let child = running.plugin_command(&["plugin", "open", "note", "--wait"]).spawn().unwrap();
    let card = running.plugin_card();

    running.waits.reply(card.wait.unwrap().id, Reply::Done).unwrap();
    let output = child.wait_with_output().unwrap();

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stdout(&output), "{\"kind\":\"done\"}\n");
}

#[test]
fn open_with_wait_prints_the_plugins_response() {
    let running = start();
    running.install_echo();
    let child = running.plugin_command(&["plugin", "open", "echo", "--wait"]).spawn().unwrap();
    let card = running.plugin_card();

    running.app.plugins.respond(card.id, serde_json::json!({ "answers": ["yes"] })).unwrap();
    let output = child.wait_with_output().unwrap();

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stdout(&output), "{\"answers\":[\"yes\"]}\n");
}

#[test]
fn open_with_wait_prints_closed_when_you_close_the_card() {
    let running = start();
    running.install_echo();
    let child = running.plugin_command(&["plugin", "open", "echo", "--wait"]).spawn().unwrap();
    let card = running.plugin_card();

    running.app.plugins.close(card.id).unwrap();
    let output = child.wait_with_output().unwrap();

    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).starts_with("Closed: "), "{}", stdout(&output));
}

#[test]
fn open_with_messages_exchanges_messages_with_the_plugin() {
    let running = start();
    running.install_echo();
    let mut child = running
        .plugin_command(&["plugin", "open", "echo", "--wait", "--messages"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let card = running.plugin_card();
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), b"{\"draft\":\"x\"}\nnot json\n{\"draft\":\"y\"}\n")
        .unwrap();

    let sent = |n: usize| running.app.plugin_messages.lock().unwrap().len() >= n;
    wait_for(|| sent(2), "the messages never reached the Plugin");
    running.app.plugins.send(card.id, serde_json::json!({ "from": "plugin" })).unwrap();
    running.app.plugins.respond(card.id, serde_json::json!({ "done": true })).unwrap();
    let output = child.wait_with_output().unwrap();

    assert_eq!(
        *running.app.plugin_messages.lock().unwrap(),
        vec![(card.id, serde_json::json!({ "draft": "x" })), (card.id, serde_json::json!({ "draft": "y" }))]
    );
    assert_eq!(stdout(&output), "{\"message\":{\"from\":\"plugin\"}}\n{\"response\":{\"done\":true}}\n");
}

#[test]
fn a_command_killed_while_it_waits_closes_the_plugins_card() {
    let running = start();
    running.install_echo();
    let mut child = running.plugin_command(&["plugin", "open", "echo", "--wait"]).spawn().unwrap();
    let card = running.plugin_card();

    child.kill().unwrap();
    child.wait().unwrap();

    wait_for(|| *running.app.plugin_closed.lock().unwrap() == vec![card.id], "the Card stayed open");
}

#[test]
fn a_wait_on_a_plugin_exits_1_when_yap_quits_unlike_closing_the_card() {
    // An app that shows the Card, then quits without an ending.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 4096];
        let _ = std::io::Read::read(&mut stream, &mut request);
        let _ = std::io::Write::write_all(
            &mut stream,
            b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{\"kind\":\"opened\",\"id\":1}\n",
        );
        drop(stream);
    });
    let running = start();
    running.install_echo();

    let output =
        yap_in(&running.app.data.0, port, &running.repo.0, &["plugin", "open", "echo", "--wait"]).output().unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("quit"), "{}", stderr(&output));
    assert!(!stdout(&output).starts_with("Closed"));
}

#[test]
fn opening_a_plugin_that_isnt_installed_or_a_file_that_isnt_json_doesnt_start_yap() {
    let running = start();
    running.install_echo();
    std::fs::write(running.repo.0.join("bad.json"), "{").unwrap();

    for (args, why) in [
        (&["plugin", "open", "nope"][..], "no Plugin nope is installed"),
        (&["plugin", "open", "echo", "bad.json"], "isn't JSON"),
        (&["plugin", "open", "echo", "gone.json"], "can't read"),
    ] {
        // On a port nothing listens on: it fails before starting the app.
        let output = yap_in(&running.app.data.0, free_port(), &running.repo.0, args).output().unwrap();
        assert_eq!(output.status.code(), Some(1), "yap {args:?}");
        assert!(stderr(&output).contains(why), "yap {args:?}: {}", stderr(&output));
    }
}

/// Waits for `condition`, up to `TIMEOUT`.
fn wait_for(condition: impl Fn() -> bool, failure: &str) {
    let start = Instant::now();
    while !condition() {
        assert!(start.elapsed() < TIMEOUT, "{failure}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

// ---------- Backends, Built-in Plugins and `yap plugin send` (#31, #32) ----------

/// The Plugin in the core's `tests/fixtures/relay`, whose Backend is `./backend.sh`.
fn relay_plugin() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../yap-core/tests/fixtures/relay")
}

impl Running {
    /// Runs `yap plugin install <relay>` with `args` after it, answering `answer` on stdin.
    fn install_relay(&self, args: &[&str], answer: &str) -> Output {
        let relay = relay_plugin();
        let mut all = vec!["plugin", "install", relay.to_str().unwrap()];
        all.extend_from_slice(args);
        let mut child = self.plugin_command(&all).stdin(Stdio::piped()).spawn().unwrap();
        use std::io::Write;
        child.stdin.take().unwrap().write_all(answer.as_bytes()).unwrap();
        child.wait_with_output().unwrap()
    }
}

#[test]
fn installing_a_plugin_with_a_backend_asks_first_naming_the_command() {
    let running = start();

    let output = running.install_relay(&[], "y\n");

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("It runs: ./backend.sh") && stderr(&output).contains("[y/N]"),
        "{}",
        stderr(&output)
    );
    assert_eq!(stdout(&output), "installed the Plugin relay\n");
}

#[test]
fn saying_no_or_nothing_installs_no_backend() {
    let running = start();

    for answer in ["n\n", ""] {
        let output = running.install_relay(&[], answer);
        assert_eq!(output.status.code(), Some(1), "{answer:?}");
        assert!(stderr(&output).contains("--yes"), "{}", stderr(&output));
    }
    assert!(!stdout(&running.plugin_command(&["plugin", "list"]).output().unwrap()).contains("relay"));
}

#[test]
fn yes_installs_a_backend_without_asking() {
    let running = start();

    let output = running.install_relay(&["--yes"], "");

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(!stderr(&output).contains("[y/N]"), "{}", stderr(&output));
}

#[test]
fn the_list_marks_built_in_plugins_and_backends() {
    let running = start();
    running.install_relay(&["--yes"], "");
    running.install_echo();

    let listed = stdout(&running.plugin_command(&["plugin", "list"]).output().unwrap());

    assert_eq!(
        listed,
        "docker  (built in; Backend: yap backend docker)\necho\nhistory  (built in; Backend: yap backend history)\nissues  (built in; Backend: yap backend issues)\nrelay  (Backend: ./backend.sh)\n"
    );
}

#[test]
fn a_built_in_plugin_cant_be_uninstalled() {
    let running = start();

    let output = running.plugin_command(&["plugin", "uninstall", "docker"]).output().unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("Built-in Plugin"), "{}", stderr(&output));
}

#[test]
fn plugin_send_hands_the_message_to_the_plugins_cards_and_a_word_as_a_string() {
    let running = start();
    running.install_echo();
    running.plugin_command(&["plugin", "open", "echo"]).output().unwrap();
    let card = running.plugin_card();

    let json = running.plugin_command(&["plugin", "send", "echo", r#"{"n":1}"#]).output().unwrap();
    let word = running.plugin_command(&["plugin", "send", &card.id.to_string(), "refresh"]).output().unwrap();

    assert_eq!((json.status.code(), stdout(&json)), (Some(0), String::new()), "{}", stderr(&json));
    assert_eq!(word.status.code(), Some(0), "{}", stderr(&word));
    assert_eq!(
        *running.app.plugin_messages.lock().unwrap(),
        [(card.id, serde_json::json!({ "n": 1 })), (card.id, serde_json::json!("refresh"))]
    );
}

#[test]
fn plugin_send_with_no_card_open_fails_saying_so() {
    let running = start();

    let output = running.plugin_command(&["plugin", "send", "echo", "1"]).output().unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("no Card of the Plugin echo"), "{}", stderr(&output));
}

// ---------- `yap backend docker` (#32) ----------

/// `yap backend docker` running against the fake `docker` in `tests/fixtures/docker`, copied to a
/// folder of its own, and the lines it writes.
struct DockerBackend {
    child: std::process::Child,
    lines: std::sync::mpsc::Receiver<serde_json::Value>,
    docker: Repo,
}

impl DockerBackend {
    /// Starts it with `PATH` holding only the fake `docker`, or, without `docker`, no `docker` at all.
    /// Its containers have no shell.
    fn start(docker: bool) -> Self {
        Self::start_with_shells(docker, "")
    }

    /// Starts it as `start` does, its containers having the `shells`, a list of words.
    fn start_with_shells(docker: bool, shells: &str) -> Self {
        let folder = Repo::new();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/docker");
        for file in ["docker", "ps.jsonl"] {
            std::fs::copy(fixtures.join(file), folder.0.join(file)).unwrap();
        }
        std::fs::write(folder.0.join("shells"), shells).unwrap();
        // Without the fake, nothing on `PATH` at all: a CI machine may have a real `docker` in `/usr/bin`.
        // The fake is a shell script, so it needs `/bin` beside it; the Backend runs `docker` itself.
        let path = if docker {
            format!("{}:/usr/bin:/bin", folder.0.display())
        } else {
            folder.0.join("empty").display().to_string()
        };
        let mut child = Command::new(YAP)
            .args(["backend", "docker"])
            .env("PATH", path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (sink, lines) = std::sync::mpsc::channel();
        let stdout = child.stdout.take().unwrap();
        std::thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::BufReader::new(stdout).lines().map_while(Result::ok) {
                let _ = sink.send(serde_json::from_str(&line).unwrap());
            }
        });
        let mut backend = Self { child, lines, docker: folder };
        backend.write(serde_json::json!({ "from": "input", "message": null }));
        backend
    }

    fn write(&mut self, line: serde_json::Value) {
        use std::io::Write;
        writeln!(self.child.stdin.as_mut().unwrap(), "{line}").unwrap();
    }

    /// The first list it sends the Card in which container `index` has a shell, once it has found it.
    fn list_with_shell(&self, index: usize) -> serde_json::Value {
        loop {
            let list = self.next();
            if list[index].get("Shell").is_some() {
                return list;
            }
        }
    }

    /// The next Terminal it opens, past the lists it still sends the Card: it goes on asking the other
    /// containers for their shells, so a list can come before the Terminal.
    fn terminal(&self) -> serde_json::Value {
        loop {
            let line = self.lines.recv_timeout(TIMEOUT).expect("the Backend opened no Terminal");
            if line["to"] != "card" {
                return line;
            }
        }
    }

    /// The next message it sends the Card.
    fn next(&self) -> serde_json::Value {
        let line = self.lines.recv_timeout(TIMEOUT).expect("the Backend sent the Card nothing");
        assert_eq!(line["to"], "card", "{line}");
        line["message"].clone()
    }

    fn file(&self, name: &str) -> PathBuf {
        self.docker.0.join(name)
    }
}

impl Drop for DockerBackend {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

#[test]
fn the_docker_backend_sends_the_card_every_container() {
    let backend = DockerBackend::start(true);

    let list = backend.next();

    let names: Vec<&str> = list.as_array().unwrap().iter().map(|c| c["Names"].as_str().unwrap()).collect();
    assert_eq!(names, ["shop-db-1", "shop-web-1", "cache"]);
    assert_eq!(list[0]["Labels"], "com.docker.compose.project=shop,com.docker.compose.service=db");
}

#[test]
fn the_docker_backend_runs_what_the_card_asks_and_sends_the_changed_list_at_once() {
    let mut backend = DockerBackend::start(true);
    backend.next();
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/docker/after-start.jsonl"),
        backend.file("after.jsonl"),
    )
    .unwrap();

    backend.write(serde_json::json!({ "from": "card", "message": { "start": ["9b1c0e5a2f33"] } }));

    let started = Instant::now();
    let list = backend.next();
    assert!(started.elapsed() < Duration::from_millis(1500), "it waited for the next round");
    assert_eq!(list[2]["State"], "running");
    assert_eq!(std::fs::read_to_string(backend.file("calls")).unwrap(), "start 9b1c0e5a2f33\n");
}

#[test]
fn the_docker_backend_runs_nothing_for_a_container_that_could_pass_for_an_option() {
    let mut backend = DockerBackend::start(true);
    backend.next();

    backend.write(serde_json::json!({ "from": "card", "message": { "stop": ["--help"] } }));
    backend.write(serde_json::json!({ "from": "card", "message": { "stop": ["cache"] } }));

    let calls = backend.file("calls");
    let start = Instant::now();
    while !calls.exists() {
        assert!(start.elapsed() < TIMEOUT, "docker stop never ran");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(std::fs::read_to_string(calls).unwrap(), "stop cache\n");
}

#[test]
fn the_docker_backend_tells_the_card_the_richest_shell_of_each_running_container() {
    let backend = DockerBackend::start_with_shells(true, "sh bash");

    let list = backend.list_with_shell(0);

    assert_eq!(list[0]["Shell"], "bash");
    assert_eq!(list[2]["State"], "exited");
    assert_eq!(list[2].get("Shell"), None, "a stopped container can't be asked: {}", list[2]);
}

#[test]
fn the_docker_backend_tells_the_card_no_shell_for_a_container_without_one() {
    let backend = DockerBackend::start_with_shells(true, "");
    backend.next();

    // The containers are asked once the Card has its first list; nothing comes of it.
    assert!(backend.lines.recv_timeout(Duration::from_secs(3)).is_err(), "it sent the list again");
}

#[test]
fn the_docker_backend_opens_a_terminal_with_the_richest_shell_in_the_container_the_card_names() {
    let mut backend = DockerBackend::start_with_shells(true, "sh bash zsh");
    backend.list_with_shell(0);

    backend.write(serde_json::json!({ "from": "card", "message": { "shell": "shop-db-1" } }));

    let line = backend.terminal();
    assert_eq!(line, serde_json::json!({ "to": "terminal", "message": "docker exec -it shop-db-1 zsh" }));
}

#[test]
fn the_docker_backend_opens_no_terminal_in_a_container_without_a_shell() {
    let mut backend = DockerBackend::start_with_shells(true, "");
    backend.next();

    backend.write(serde_json::json!({ "from": "card", "message": { "shell": "shop-db-1" } }));

    assert!(backend.lines.recv_timeout(Duration::from_secs(3)).is_err(), "it opened a Terminal");
}

#[test]
fn the_docker_backend_opens_no_terminal_for_a_container_that_could_say_more_than_a_name() {
    let mut backend = DockerBackend::start_with_shells(true, "sh");
    backend.list_with_shell(0);

    backend.write(serde_json::json!({ "from": "card", "message": { "shell": "x; rm -rf ~" } }));
    backend.write(serde_json::json!({ "from": "card", "message": { "shell": "--help" } }));
    backend.write(serde_json::json!({ "from": "card", "message": { "shell": "shop-db-1" } }));

    let line = backend.terminal();
    assert_eq!(line, serde_json::json!({ "to": "terminal", "message": "docker exec -it shop-db-1 sh" }));
}

#[test]
fn the_docker_backend_says_in_the_card_when_docker_isnt_installed() {
    let backend = DockerBackend::start(false);

    let message = backend.next();

    assert!(message["error"].as_str().unwrap().contains("isn't installed"), "{message}");
}

#[test]
fn the_docker_backend_says_in_the_card_when_docker_isnt_running() {
    let backend = DockerBackend::start(true);

    std::fs::write(backend.file("down"), "").unwrap();

    // The first list may have come before Docker went down; the next round says so.
    let message = loop {
        let message = backend.next();
        if message.get("error").is_some() {
            break message;
        }
    };

    assert!(message["error"].as_str().unwrap().contains("Is the docker daemon running?"), "{message}");
}

#[test]
fn the_docker_backend_exits_when_its_card_closes() {
    let mut backend = DockerBackend::start(true);
    backend.next();

    backend.write(serde_json::json!({ "from": "closed" }));

    let status = backend.child.wait().unwrap();
    assert!(status.success());
}

#[test]
fn the_docker_backend_sends_nothing_when_docker_only_lists_networks_in_another_order() {
    let backend = DockerBackend::start(true);
    backend.next();
    let list = std::fs::read_to_string(backend.file("ps.jsonl")).unwrap();
    std::fs::write(
        backend.file("ps.jsonl"),
        list.replace(r#""Networks":"shop_default""#, r#""Networks":"shop_default,proxy""#),
    )
    .unwrap();
    backend.next();

    let list = std::fs::read_to_string(backend.file("ps.jsonl")).unwrap();
    std::fs::write(backend.file("ps.jsonl"), list.replace("shop_default,proxy", "proxy,shop_default")).unwrap();
    std::thread::sleep(Duration::from_secs(3));
    std::fs::write(backend.file("ps.jsonl"), list.replace(r#""State":"exited""#, r#""State":"dead""#)).unwrap();

    assert_eq!(backend.next()[2]["State"], "dead", "it sent the list again only for the networks' order");
}

#[test]
fn the_docker_backend_sends_nothing_when_only_the_times_docker_shows_moved_on() {
    let backend = DockerBackend::start(true);
    backend.next();
    let list = std::fs::read_to_string(backend.file("ps.jsonl")).unwrap();

    std::fs::write(
        backend.file("ps.jsonl"),
        list.replace("Up 2 hours", "Up 3 hours").replace("9 days ago", "10 days ago"),
    )
    .unwrap();
    std::thread::sleep(Duration::from_secs(3));
    std::fs::write(backend.file("ps.jsonl"), list.replace(r#""State":"exited""#, r#""State":"dead""#)).unwrap();

    assert_eq!(backend.next()[2]["State"], "dead", "it sent the list again only for the times");
}

// ---------- `yap backend history` (ADR 0016) ----------

/// `yap backend history` on a repository of its own, opened with an input, and told a Workspace
/// whose one Place is that repository.
struct HistoryBackend {
    child: std::process::Child,
    lines: std::sync::mpsc::Receiver<serde_json::Value>,
    repo: Repo,
}

impl HistoryBackend {
    /// Starts it with `input`, once `prepare` has had the repository.
    fn start(input: serde_json::Value, prepare: impl FnOnce(&Path)) -> Self {
        let repo = Repo::new();
        prepare(&repo.0);
        let mut child = Command::new(YAP)
            .args(["backend", "history"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (sink, lines) = std::sync::mpsc::channel();
        let stdout = child.stdout.take().unwrap();
        std::thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::BufReader::new(stdout).lines().map_while(Result::ok) {
                let _ = sink.send(serde_json::from_str(&line).unwrap());
            }
        });
        let mut backend = Self { child, lines, repo };
        let root = backend.root();
        backend.write(serde_json::json!({ "from": "input", "message": input }));
        let place = serde_json::json!({ "root": root, "name": "app", "badges": [], "git": true, "worktree": false });
        backend.write(serde_json::json!({ "from": "workspace", "message": { "root": root, "places": [place] } }));
        backend
    }

    fn root(&self) -> String {
        self.repo.0.to_string_lossy().into_owned()
    }

    fn write(&mut self, line: serde_json::Value) {
        use std::io::Write;
        writeln!(self.child.stdin.as_mut().unwrap(), "{line}").unwrap();
    }

    /// Sends the Card's `message` to it.
    fn ask(&mut self, message: serde_json::Value) {
        self.write(serde_json::json!({ "from": "card", "message": message }));
    }

    /// What it next sends the Card under `key`, skipping the rest.
    fn next(&self, key: &str) -> serde_json::Value {
        loop {
            let line = self.lines.recv_timeout(TIMEOUT).expect("the Backend sent the Card nothing");
            assert_eq!(line["to"], "card", "{line}");
            if let Some(value) = line["message"].get(key) {
                return value.clone();
            }
        }
    }
}

impl Drop for HistoryBackend {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

/// Commits what changed in the repository at `path`, with `message`.
fn commit_all(path: &Path, message: &str) {
    let git = |args: &[&str]| assert!(Command::new("git").arg("-C").arg(path).args(args).status().unwrap().success());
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
        message,
    ]);
}

#[test]
fn the_history_backend_shows_the_workspace_roots_checkout_and_its_commits() {
    let backend = HistoryBackend::start(serde_json::Value::Null, |_| {});

    let places = backend.next("places");
    let show = backend.next("show");
    let log = backend.next("log");

    assert_eq!(places[0]["root"], backend.root());
    assert_eq!(places[0]["workspaceRoot"], true);
    assert_eq!((show["root"].as_str(), &show["path"]), (Some(backend.root().as_str()), &serde_json::Value::Null));
    let subjects: Vec<&str> =
        log["commits"].as_array().unwrap().iter().map(|c| c["subject"].as_str().unwrap()).collect();
    assert_eq!(subjects, ["first"]);
}

#[test]
fn the_history_backend_opens_narrowed_to_a_file_with_a_commit_selected() {
    let backend = HistoryBackend::start(serde_json::json!({ "path": "src/auth.rs", "commit": "HEAD" }), |_| {});

    let show = backend.next("show");

    assert_eq!(show["path"], "src/auth.rs");
    assert_eq!(show["commit"].as_str().map(str::len), Some(40));
}

#[test]
fn the_history_backend_says_why_when_the_input_names_no_commit() {
    let backend = HistoryBackend::start(serde_json::json!({ "commit": "deadbeef" }), |_| {});

    let error = backend.next("error");

    assert!(error.as_str().unwrap().contains("deadbeef isn't a commit"), "{error}");
}

#[test]
fn the_history_backend_lists_the_uncommitted_changes() {
    let backend = HistoryBackend::start(serde_json::Value::Null, |repo| {
        std::fs::write(repo.join("src/auth.rs"), "fn login() { retry(); }\n").unwrap();
    });

    let log = backend.next("log");

    assert_eq!(log["working"], serde_json::json!([{ "path": "src/auth.rs", "change": "modified", "lines": [1, 1] }]));
}

#[test]
fn the_history_backend_answers_a_commits_files_and_a_files_diff() {
    let mut backend = HistoryBackend::start(serde_json::Value::Null, |repo| {
        std::fs::write(repo.join("src/auth.rs"), "fn login() { retry(); }\n").unwrap();
        commit_all(repo, "retry");
    });
    let log = backend.next("log");
    let hash = log["commits"][0]["hash"].as_str().unwrap().to_owned();
    let root = backend.root();

    backend.ask(serde_json::json!({ "files": { "root": root, "hash": hash } }));
    let files = backend.next("files");
    backend.ask(
        serde_json::json!({ "diff": { "root": root, "hash": hash, "path": "src/auth.rs", "change": "modified" } }),
    );
    let diff = backend.next("diff");

    assert_eq!(files["files"], serde_json::json!([{ "path": "src/auth.rs", "change": "modified", "lines": [1, 1] }]));
    assert_eq!(
        (diff["originalText"].as_str(), diff["text"].as_str()),
        (Some("fn login() {}\n"), Some("fn login() { retry(); }\n"))
    );
    assert_eq!(diff["binary"], false);
}

#[test]
fn the_history_backend_reads_no_folder_outside_the_workspace() {
    let mut backend = HistoryBackend::start(serde_json::Value::Null, |_| {});
    backend.next("log");
    let elsewhere = Repo::new();
    let root = elsewhere.0.to_string_lossy().into_owned();

    backend.ask(serde_json::json!({ "files": { "root": root, "hash": "HEAD" } }));
    let files = backend.next("files");
    backend.ask(serde_json::json!({ "show": { "root": root } }));
    let error = backend.next("error");

    assert!(files["error"].as_str().unwrap().contains("isn't a checkout in the Workspace"), "{files}");
    assert!(files.get("files").is_none());
    assert!(error.as_str().unwrap().contains("isn't a checkout in the Workspace"), "{error}");
}

#[test]
fn the_history_backend_shows_what_the_command_line_asks() {
    let mut backend = HistoryBackend::start(serde_json::Value::Null, |_| {});
    backend.next("show");

    backend.write(serde_json::json!({ "from": "command", "message": { "show": { "path": "src/auth.rs" } } }));
    let show = backend.next("show");
    let log = backend.next("log");

    assert_eq!((&show["path"], &log["path"]), (&serde_json::json!("src/auth.rs"), &serde_json::json!("src/auth.rs")));
}

#[test]
fn the_history_backend_shows_what_its_action_on_a_viewer_asks() {
    let mut backend = HistoryBackend::start(serde_json::Value::Null, |_| {});
    backend.next("show");
    let root = backend.root();

    backend.write(serde_json::json!({ "from": "action", "message": { "root": root, "path": "src/auth.rs" } }));
    let show = backend.next("show");
    let log = backend.next("log");

    assert_eq!((&show["path"], &log["path"]), (&serde_json::json!("src/auth.rs"), &serde_json::json!("src/auth.rs")));
}
