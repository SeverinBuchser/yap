//! Seam A: a Plugin's Backend at work (ADR 0013), in-process, with the real `relay` Backend (a shell
//! script in `tests/fixtures/relay`) and a fake host for the window: when it starts and stops, the
//! lines it reads and writes, and how its Card and the command waiting on it end.

mod common;

use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::Folder;
use common::session::{Home, Running, wait_for, wait_until};
use serde_json::{Value, json};
use yap_core::{PluginError, PluginEvent, PluginHost, Plugins, Program, Reply, SendTo, ShellIntegration, WindowId};

/// What the window heard from the Cards' Backends.
#[derive(Debug, Clone, PartialEq)]
enum Heard {
    Frontend(u64, Value),
    End(u64),
    Failed(u64, String),
    /// With what the Terminal is handed to be heard by its Backend.
    Terminal(WindowId, u64, String, Option<u64>),
}

#[derive(Default)]
struct Host(Mutex<Vec<Heard>>);

impl PluginHost for Host {
    fn to_frontend(&self, _window: WindowId, id: u64, message: Value) {
        self.0.lock().unwrap().push(Heard::Frontend(id, message));
    }
    fn end_card(&self, _window: WindowId, id: u64) {
        self.0.lock().unwrap().push(Heard::End(id));
    }
    fn backend_failed(&self, _window: WindowId, id: u64, why: String) {
        self.0.lock().unwrap().push(Heard::Failed(id, why));
    }
    fn open_terminal(&self, window: WindowId, id: u64, run: String, hears: Option<u64>) {
        self.0.lock().unwrap().push(Heard::Terminal(window, id, run, hears));
    }
}

/// The installed `relay` Plugin, a host listening to it, and yap's folder.
struct Relay {
    plugins: Plugins,
    host: Arc<Host>,
    data: Folder,
}

const WINDOW: WindowId = WindowId(1);

impl Relay {
    fn new() -> Self {
        let data = Folder::new();
        let plugins = Plugins::new(data.path().join("plugins"));
        let relay = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/relay");
        plugins.install(&relay, |_| true).unwrap();
        let host = Arc::new(Host::default());
        plugins.set_host(Arc::clone(&host) as Arc<dyn PluginHost>);
        Self { plugins, host, data }
    }

    /// Opens a Card with `input` and starts its Backend, as the page does once the Frontend loaded.
    fn open(&self, input: Value, wait: bool) -> (u64, Option<Receiver<PluginEvent>>) {
        let plugin = self.plugins.load("relay").unwrap();
        let (id, events) = self.plugins.open_card(WINDOW, wait, &plugin, input);
        self.plugins.card_ready(id);
        (id, events)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.data.path().join("plugins/relay").join(name)
    }

    /// The lines the Backend read, once it has read `count`.
    fn received(&self, count: usize) -> Vec<Value> {
        let read = || std::fs::read_to_string(self.file("received")).unwrap_or_default();
        wait_for(
            || read().lines().count() >= count,
            || {
                let pid = std::fs::read_to_string(self.file("pid")).ok();
                format!(
                    "the Backend (pid {pid:?}) read only: {}; the window heard {:?}",
                    read(),
                    self.host.0.lock().unwrap()
                )
            },
        );
        read().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    /// Waits until the window has heard `what`.
    fn heard(&self, what: Heard) {
        wait_for(
            || self.host.0.lock().unwrap().contains(&what),
            || format!("{what:?} not in {:?}", self.host.0.lock().unwrap()),
        );
    }

    fn failure(&self) -> String {
        wait_until(
            || self.host.0.lock().unwrap().iter().any(|h| matches!(h, Heard::Failed(..))),
            "no failure was heard",
        );
        self.host
            .0
            .lock()
            .unwrap()
            .iter()
            .find_map(|h| match h {
                Heard::Failed(_, why) => Some(why.clone()),
                _ => None,
            })
            .unwrap()
    }

    /// Whether the Backend's process is gone.
    fn backend_gone(&self) -> bool {
        let pid = std::fs::read_to_string(self.file("pid")).unwrap();
        !std::process::Command::new("kill")
            .args(["-0", pid.trim()])
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success()
    }
}

/// A zsh with yap's shell integration, in `home`.
fn zsh(home: &Home) -> Running {
    let integration = ShellIntegration::install(&home.path().join("integration")).unwrap();
    Running::start(&home.program(Program::new("/bin/zsh").arg("-l")).with_integration(&integration))
}

impl Relay {
    /// Has Card `id`'s Backend ask for a Terminal, by sending it `message`, and runs the command
    /// line it asked for in `terminal`, as the window does with a new Terminal.
    fn open_terminal_in(&self, id: u64, message: &str, terminal: &Running) {
        self.plugins.send(id, json!(message)).unwrap();
        let asked = || {
            self.host.0.lock().unwrap().iter().find_map(|h| match h {
                Heard::Terminal(_, card, run, hears) if *card == id => Some((run.clone(), *hears)),
                _ => None,
            })
        };
        wait_until(|| asked().is_some(), "the Backend asked for no Terminal");
        let (run, hears) = asked().unwrap();
        self.plugins.run_in_terminal(&terminal.session, &run, hears);
    }
}

#[test]
fn a_backend_that_gave_an_id_hears_when_its_terminals_command_ends() {
    let (relay, home) = (Relay::new(), Home::new());
    let (id, _) = relay.open(Value::Null, false);
    let terminal = zsh(&home);

    relay.open_terminal_in(id, "heard terminal", &terminal);

    assert_eq!(relay.received(4)[3], json!({ "from": "terminal", "message": { "id": "login", "ended": true } }));
}

#[test]
fn a_backend_that_gave_an_id_hears_when_its_terminal_closes_mid_command() {
    let (relay, home) = (Relay::new(), Home::new());
    let (id, _) = relay.open(Value::Null, false);
    let terminal = zsh(&home);
    relay.open_terminal_in(id, "long terminal", &terminal);
    wait_until(|| terminal.session.running().is_some_and(|r| r.name() == "cat"), "the command never ran");

    drop(terminal);

    assert_eq!(relay.received(4)[3], json!({ "from": "terminal", "message": { "id": "login", "closed": true } }));
}

#[test]
fn a_backend_hears_of_its_terminal_only_once() {
    let (relay, home) = (Relay::new(), Home::new());
    let (id, _) = relay.open(Value::Null, false);
    let terminal = zsh(&home);
    relay.open_terminal_in(id, "heard terminal", &terminal);
    relay.received(4);

    drop(terminal);
    relay.plugins.send(id, json!("after")).unwrap();

    assert_eq!(relay.received(5)[4], json!({ "from": "card", "message": "after" }));
}

#[test]
fn a_terminal_without_shell_integration_tells_its_backend_nothing() {
    let (relay, home) = (Relay::new(), Home::new());
    let (id, _) = relay.open(Value::Null, false);
    let terminal = Running::start(&home.program(Program::new("/bin/sh")));
    relay.open_terminal_in(id, "heard terminal", &terminal);

    drop(terminal);
    relay.plugins.send(id, json!("after")).unwrap();

    assert_eq!(relay.received(4)[3], json!({ "from": "card", "message": "after" }));
}

fn next(events: &Receiver<PluginEvent>) -> PluginEvent {
    events.recv_timeout(Duration::from_secs(10)).unwrap()
}

#[test]
fn the_backend_reads_the_cards_input_first_and_what_it_writes_reaches_the_frontend() {
    let relay = Relay::new();

    let (id, _) = relay.open(json!({ "rows": 3 }), false);

    assert_eq!(relay.received(2)[0], json!({ "from": "input", "message": { "rows": 3 } }));
    relay.heard(Heard::Frontend(id, json!({ "from": "input", "message": { "rows": 3 } })));
}

#[test]
fn right_after_its_input_the_backend_reads_whether_a_command_waits_on_its_card() {
    for wait in [true, false] {
        let relay = Relay::new();

        relay.open(Value::Null, wait);

        assert_eq!(relay.received(2)[1], json!({ "from": "waiting", "message": wait }), "wait: {wait}");
    }
}

#[test]
fn a_reply_tells_the_backend_that_no_command_waits_any_more() {
    let relay = Relay::new();
    let (id, events) = relay.open(Value::Null, true);

    relay.plugins.replied(id, Reply::new(Some("the second".to_owned()), Vec::new())).unwrap();

    assert_eq!(relay.received(3)[2], json!({ "from": "waiting", "message": false }));
    assert!(matches!(next(&events.unwrap()), PluginEvent::Replied(_)));
}

#[test]
fn a_command_that_went_away_no_longer_waits_before_the_backend_is_told_to_close() {
    let relay = Relay::new();
    let (id, _) = relay.open(Value::Null, true);
    relay.received(2);

    relay.plugins.forget(id);

    assert_eq!(relay.received(4)[2..], [json!({ "from": "waiting", "message": false }), json!({ "from": "closed" })]);
}

#[test]
fn the_backend_starts_only_once_the_frontend_has_loaded_and_gets_what_came_before() {
    let relay = Relay::new();
    let plugin = relay.plugins.load("relay").unwrap();
    let (id, _) = relay.plugins.open_card(WINDOW, false, &plugin, Value::Null);
    relay.plugins.send(id, json!("early")).unwrap();
    assert!(!relay.file("pid").exists(), "it started before the Frontend loaded");

    relay.plugins.card_ready(id);

    assert_eq!(relay.received(3)[2], json!({ "from": "card", "message": "early" }));
}

#[test]
fn what_the_frontend_sends_goes_to_the_backend_not_to_the_command() {
    let relay = Relay::new();
    let (id, events) = relay.open(Value::Null, true);

    relay.plugins.send(id, json!({ "start": ["abc"] })).unwrap();

    assert_eq!(relay.received(3)[2], json!({ "from": "card", "message": { "start": ["abc"] } }));
    assert!(events.unwrap().try_recv().is_err(), "the command heard the Frontend");
}

#[test]
fn the_command_line_talks_to_the_backend_and_hears_what_it_says_to_the_command() {
    let relay = Relay::new();
    let (id, events) = relay.open(Value::Null, true);

    let for_frontend = relay.plugins.command_message(id, json!("say")).unwrap();

    assert_eq!(for_frontend, None);
    assert_eq!(relay.received(3)[2], json!({ "from": "command", "message": "say" }));
    assert_eq!(next(&events.unwrap()), PluginEvent::Message(json!("said")));
}

#[test]
fn without_a_backend_the_command_lines_message_is_for_the_frontend() {
    let relay = Relay::new();
    let echo = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/echo");
    relay.plugins.install(&echo, |_| true).unwrap();
    let (id, _) = relay.plugins.open_card(WINDOW, false, &relay.plugins.load("echo").unwrap(), Value::Null);

    assert_eq!(relay.plugins.command_message(id, json!(1)).unwrap(), Some(json!(1)));
}

#[test]
fn an_actions_input_goes_to_the_backend_of_the_card_it_reuses() {
    let relay = Relay::new();
    let (id, _) = relay.open(Value::Null, false);

    let for_frontend = relay.plugins.action(id, json!({ "path": "src/auth.rs" })).unwrap();

    assert_eq!(for_frontend, None);
    assert_eq!(relay.received(3)[2], json!({ "from": "action", "message": { "path": "src/auth.rs" } }));
}

#[test]
fn without_a_backend_an_actions_input_is_for_the_frontend() {
    let relay = Relay::new();
    let echo = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/echo");
    relay.plugins.install(&echo, |_| true).unwrap();
    let (id, _) = relay.plugins.open_card(WINDOW, false, &relay.plugins.load("echo").unwrap(), Value::Null);

    assert_eq!(relay.plugins.action(id, json!(1)).unwrap(), Some(json!(1)));
}

#[test]
fn the_backends_response_answers_the_command_and_ends_the_card() {
    let relay = Relay::new();
    let (id, events) = relay.open(Value::Null, true);

    relay.plugins.command_message(id, json!("answer")).unwrap();

    assert_eq!(next(&events.unwrap()), PluginEvent::Response(json!("answered")));
    relay.heard(Heard::End(id));
    assert_eq!(relay.plugins.window_of(id), None);
    wait_until(|| relay.backend_gone(), "the Backend still runs");
}

#[test]
fn the_backend_opens_a_terminal_running_a_command_line_in_its_cards_window_opened_from_its_card() {
    let relay = Relay::new();
    let (id, _) = relay.open(Value::Null, false);

    relay.plugins.send(id, json!("terminal")).unwrap();

    relay.heard(Heard::Terminal(WINDOW, id, "echo from relay".to_owned(), None));
}

#[test]
fn a_backend_asking_for_a_terminal_with_no_command_line_opens_none() {
    let relay = Relay::new();
    let (id, _) = relay.open(Value::Null, false);

    relay.plugins.send(id, json!("blank terminal")).unwrap();
    relay.plugins.send(id, json!("terminal")).unwrap();

    relay.heard(Heard::Terminal(WINDOW, id, "echo from relay".to_owned(), None));
    let terminals = relay.host.0.lock().unwrap().iter().filter(|h| matches!(h, Heard::Terminal(..))).count();
    assert_eq!(terminals, 1, "{:?}", relay.host.0.lock().unwrap());
}

#[test]
fn the_backends_path_has_the_folders_docker_desktop_puts_docker_in() {
    let relay = Relay::new();
    let (id, _) = relay.open(Value::Null, false);

    relay.plugins.send(id, json!("path")).unwrap();

    let path = wait_for_path(&relay, id);
    let folders: Vec<PathBuf> = std::env::split_paths(&path).collect();
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    assert!(folders.contains(&home.join(".docker/bin")), "{path}");
    assert!(folders.contains(&PathBuf::from("/Applications/Docker.app/Contents/Resources/bin")), "{path}");
}

/// The `PATH` the Backend told Card `id`, once it has.
fn wait_for_path(relay: &Relay, id: u64) -> String {
    let told = || {
        relay.host.0.lock().unwrap().iter().find_map(|h| match h {
            Heard::Frontend(card, Value::String(path)) if *card == id && path.contains('/') => Some(path.clone()),
            _ => None,
        })
    };
    wait_until(|| told().is_some(), "the Backend didn't tell its PATH");
    told().unwrap()
}

#[test]
fn a_backend_that_exits_with_0_closes_its_card() {
    let relay = Relay::new();
    let (id, events) = relay.open(Value::Null, true);

    relay.plugins.send(id, json!("exit")).unwrap();

    relay.heard(Heard::End(id));
    assert_eq!(next(&events.unwrap()), PluginEvent::Closed);
}

#[test]
fn a_backend_that_fails_leaves_its_card_open_with_the_end_of_its_stderr() {
    let relay = Relay::new();
    let (id, events) = relay.open(Value::Null, true);

    relay.plugins.send(id, json!("fail")).unwrap();

    let why = relay.failure();
    assert!(why.contains("exited with 3") && why.contains("first line\nit broke"), "{why}");
    assert_eq!(relay.plugins.window_of(id), Some(WINDOW));
    relay.plugins.close(id).unwrap();
    assert_eq!(next(&events.unwrap()), PluginEvent::Closed);
}

#[test]
fn a_backend_that_cant_start_says_why_in_its_card() {
    let relay = Relay::new();
    std::fs::remove_file(relay.file("backend.sh")).unwrap();

    let (id, _) = relay.open(Value::Null, false);

    assert!(relay.failure().contains("can't start its Backend"));
    assert_eq!(relay.plugins.window_of(id), Some(WINDOW));
}

#[test]
fn closing_the_card_tells_the_backend_and_stops_it() {
    let relay = Relay::new();
    let (id, events) = relay.open(Value::Null, true);
    relay.received(2);

    relay.plugins.close(id).unwrap();

    assert_eq!(relay.received(3)[2], json!({ "from": "closed" }));
    wait_until(|| relay.backend_gone(), "the Backend still runs");
    assert_eq!(next(&events.unwrap()), PluginEvent::Closed);
}

#[test]
fn a_backend_that_ignores_sigterm_is_killed() {
    let relay = Relay::new();
    let (id, _) = relay.open(Value::Null, false);
    relay.plugins.send(id, json!("stubborn")).unwrap();
    relay.received(3);

    relay.plugins.close(id).unwrap();

    wait_until(|| relay.backend_gone(), "the Backend still runs");
}

#[test]
fn the_frontends_response_goes_to_the_backend_and_the_card_ends() {
    let relay = Relay::new();
    let (id, events) = relay.open(Value::Null, true);
    relay.received(2);

    relay.plugins.respond(id, json!({ "picked": 2 })).unwrap();

    assert_eq!(
        relay.received(4)[2..],
        [json!({ "from": "respond", "message": { "picked": 2 } }), json!({ "from": "closed" })]
    );
    assert_eq!(next(&events.unwrap()), PluginEvent::Closed);
    assert_eq!(relay.plugins.window_of(id), None);
}

#[test]
fn a_response_before_the_frontend_has_loaded_still_goes_to_the_backend() {
    let relay = Relay::new();
    // The Backend gets a second to read `closed` once it has started. The first run of a script
    // just copied can take longer than that while macOS checks it, so it has run once before.
    let (first, _) = relay.open(Value::Null, false);
    relay.received(1);
    relay.plugins.close(first).unwrap();
    wait_until(|| relay.backend_gone(), "the first Backend still runs");
    std::fs::remove_file(relay.file("received")).unwrap();
    let plugin = relay.plugins.load("relay").unwrap();
    let (id, events) = relay.plugins.open_card(WINDOW, true, &plugin, Value::Null);

    relay.plugins.respond(id, json!({ "picked": 2 })).unwrap();

    assert_eq!(relay.received(4)[2], json!({ "from": "respond", "message": { "picked": 2 } }));
    assert_eq!(next(&events.unwrap()), PluginEvent::Closed);
}

#[test]
fn closing_the_window_stops_its_cards_backends() {
    let relay = Relay::new();
    relay.open(Value::Null, false);
    relay.received(1);

    relay.plugins.window_gone(WINDOW, false);

    wait_until(|| relay.backend_gone(), "the Backend still runs");
}

#[test]
fn yap_plugin_send_reaches_every_card_of_a_plugin_in_the_window_or_one_card() {
    let relay = Relay::new();
    let (first, _) = relay.open(Value::Null, false);
    let (second, _) = relay.open(Value::Null, false);

    assert_eq!(relay.plugins.cards_for(WINDOW, &SendTo::parse("relay")).unwrap(), [first, second]);
    assert_eq!(relay.plugins.cards_for(WINDOW, &SendTo::parse(&second.to_string())).unwrap(), [second]);
    let elsewhere = relay.plugins.cards_for(WindowId(2), &SendTo::parse("relay"));
    assert!(matches!(elsewhere, Err(PluginError::NoCardOf(_))), "{elsewhere:?}");
    assert!(matches!(relay.plugins.cards_for(WINDOW, &SendTo::Card(99)), Err(PluginError::NoCard(99))));
}

#[test]
fn quitting_stops_every_backend_and_ends_the_waits_with_no_ending() {
    let relay = Relay::new();
    let (_, events) = relay.open(Value::Null, true);
    relay.received(1);

    relay.plugins.quit();

    wait_until(|| relay.backend_gone(), "the Backend still runs");
    let ended = events.unwrap().recv_timeout(Duration::from_secs(10));
    assert_eq!(ended, Err(std::sync::mpsc::RecvTimeoutError::Disconnected));
}

#[test]
fn the_backend_hears_its_windows_workspace_after_its_input_and_again_only_when_it_changed() {
    let relay = Relay::new();
    let folder = Folder::repo(&[("a.txt", "a\n")]);
    let workspace = yap_core::Workspace::of_folder(folder.path()).unwrap();
    let plugin = relay.plugins.load("relay").unwrap();
    let (id, _) = relay.plugins.open_card(WINDOW, false, &plugin, json!(null));

    relay.plugins.tell_workspace(WINDOW, id, &workspace);
    relay.plugins.card_ready(id);
    relay.plugins.tell_workspace(WINDOW, id, &workspace);
    relay.plugins.tell_workspace(WindowId(2), id, &workspace);
    relay.plugins.send(id, json!("after")).unwrap();

    let received = relay.received(4);
    assert_eq!(received[0]["from"], "input");
    assert_eq!(received[1]["from"], "waiting");
    assert_eq!(received[2]["from"], "workspace");
    let place = &received[2]["message"]["places"][0];
    assert_eq!((place["root"].as_str(), &place["git"]), (folder.path().canonicalize().unwrap().to_str(), &json!(true)));
    assert_eq!(received[3], json!({ "from": "card", "message": "after" }));
}
