//! Seam A: a Session in-process, running real Programs in a real PTY.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use yap_core::{Program, Session, Size};

const SIZE: Size = Size { rows: 24, cols: 80 };

/// How long a test waits for a Program before it fails.
const TIMEOUT: Duration = Duration::from_secs(10);

/// A started Session with everything it reported so far.
struct Running {
    session: Session,
    output: Arc<Mutex<Vec<u8>>>,
    exit: Arc<Mutex<Option<Option<u32>>>>,
}

impl Running {
    fn start(program: &Program) -> Self {
        let output = Arc::new(Mutex::new(Vec::new()));
        let exit = Arc::new(Mutex::new(None));
        let (out, ended) = (Arc::clone(&output), Arc::clone(&exit));
        let session = Session::start(
            program,
            SIZE,
            move |bytes| out.lock().unwrap().extend_from_slice(bytes),
            move |code| *ended.lock().unwrap() = Some(code),
        )
        .unwrap();
        Self { session, output, exit }
    }

    fn output(&self) -> String {
        String::from_utf8_lossy(&self.output.lock().unwrap()).into_owned()
    }

    fn wait_for_output(&self, text: &str) {
        wait_until(|| self.output().contains(text), &format!("output never contained {text:?}: {:?}", self.output()));
    }

    fn wait_for_exit(&self) -> Option<u32> {
        wait_until(|| self.exit.lock().unwrap().is_some(), "the Program never reported its exit");
        self.exit.lock().unwrap().unwrap()
    }
}

fn wait_until(mut condition: impl FnMut() -> bool, failure: &str) {
    let start = Instant::now();
    while !condition() {
        assert!(start.elapsed() < TIMEOUT, "{failure}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn sh(script: &str) -> Program {
    Program::new("/bin/sh").arg("-c").arg(script)
}

#[test]
fn what_the_program_prints_reaches_the_output() {
    let running = Running::start(&sh("echo hello from the pty"));

    running.wait_for_output("hello from the pty");
}

#[test]
fn input_reaches_the_program() {
    let running = Running::start(&sh("read line; echo \"got:$line\""));

    running.session.write(b"ping\n").unwrap();

    running.wait_for_output("got:ping");
}

#[test]
fn the_program_sees_the_new_size_after_a_resize() {
    let running = Running::start(&sh("read _; stty size"));

    running.session.resize(Size { rows: 40, cols: 120 }).unwrap();
    running.session.write(b"\n").unwrap();

    running.wait_for_output("40 120");
}

#[test]
fn the_program_runs_as_a_truecolor_xterm() {
    let running = Running::start(&sh("echo \"$TERM $COLORTERM $TERM_PROGRAM\""));

    running.wait_for_output("xterm-256color truecolor yap");
}

#[test]
fn the_program_runs_in_its_working_directory() {
    let dir = std::env::temp_dir().canonicalize().unwrap();

    let running = Running::start(&sh("pwd -P").cwd(&dir));

    running.wait_for_output(dir.to_str().unwrap());
}

#[test]
fn the_exit_code_is_reported_when_the_program_exits() {
    let running = Running::start(&sh("exit 3"));

    let code = running.wait_for_exit();

    assert_eq!(code, Some(3), "the exit code got lost");
}

#[test]
fn starting_a_program_that_doesnt_exist_fails() {
    let result = Session::start(&Program::new("/no/such/program"), SIZE, |_| {}, |_| {});

    assert!(result.is_err(), "a missing Program started");
}

#[test]
fn dropping_the_session_ends_the_program() {
    let running = Running::start(&sh("sleep 600"));
    let exit = Arc::clone(&running.exit);

    drop(running.session);

    wait_until(|| exit.lock().unwrap().is_some(), "the Program outlived its Session");
}

#[test]
fn input_written_in_many_pieces_arrives_in_order() {
    let running = Running::start(&sh("read line; echo \"got:$line\""));
    let typed = "the quick brown fox jumps over the lazy dog";

    for c in typed.bytes() {
        running.session.write(&[c]).unwrap();
    }
    running.session.write(b"\n").unwrap();

    running.wait_for_output(&format!("got:{typed}"));
}

#[test]
fn the_working_directory_follows_cd_in_the_program() {
    let dir = std::env::temp_dir().canonicalize().unwrap();
    let running = Running::start(&sh(&format!("cd '{}' && echo moved; read _", dir.display())));
    running.wait_for_output("moved");

    let session = &running.session;

    wait_until(|| session.working_dir().as_deref() == Some(dir.as_path()), "the Working directory never followed cd");
}

#[test]
fn the_foreground_is_named_after_the_command_it_runs() {
    let running = Running::start(&sh("exec sleep 600"));

    let session = &running.session;

    wait_until(|| session.foreground_name().as_deref() == Some("sleep"), "the foreground was never named sleep");
}

#[test]
fn a_program_given_by_path_is_named_by_its_last_part() {
    let running = Running::start(&sh("read _"));

    let session = &running.session;

    wait_until(|| session.foreground_name().as_deref() == Some("sh"), "/bin/sh was never named sh");
}

#[test]
fn the_program_gets_yaps_claude_code_plugin_after_the_plugin_folders_you_set() {
    let program = sh("echo \"dirs:$CLAUDE_CODE_PLUGIN_DIRS\"").env("CLAUDE_CODE_PLUGIN_DIRS", "/yours");

    let running = Running::start(&program.with_claude_plugin(std::path::Path::new("/yap/plugin")));

    running.wait_for_output("dirs:/yours:/yap/plugin");
}

#[test]
fn the_program_gets_yaps_claude_code_plugin_alone_when_you_set_none() {
    let program = sh("echo \"dirs:$CLAUDE_CODE_PLUGIN_DIRS.\"").env("CLAUDE_CODE_PLUGIN_DIRS", "");

    let running = Running::start(&program.with_claude_plugin(std::path::Path::new("/yap/plugin")));

    running.wait_for_output("dirs:/yap/plugin.");
}

fn login_shell(shell: Option<&str>, user_database: Option<&str>) -> Program {
    Program::login_shell_of(shell.map(str::to_owned), user_database.map(str::to_owned))
}

#[test]
fn a_login_shell_is_the_one_shell_names_and_runs_as_a_login_shell() {
    let program = login_shell(Some("/usr/bin/fish"), Some("/bin/zsh"));

    assert_eq!((program.command(), program.args()), ("/usr/bin/fish", ["-l".to_owned()].as_slice()));
}

#[test]
fn a_login_shell_without_shell_is_the_one_the_user_database_records() {
    assert_eq!(login_shell(None, Some("/usr/bin/bash")).command(), "/usr/bin/bash");
    assert_eq!(login_shell(Some(""), Some("/usr/bin/bash")).command(), "/usr/bin/bash");
}

#[test]
fn a_login_shell_is_bin_sh_when_nothing_names_one() {
    assert_eq!(login_shell(None, None).command(), "/bin/sh");
    assert_eq!(login_shell(Some(""), Some("")).command(), "/bin/sh");
}

#[test]
fn the_login_shell_of_this_user_is_a_shell_that_exists() {
    let program = Program::login_shell();

    assert!(std::path::Path::new(program.command()).exists() || !program.command().starts_with('/'), "{program:?}");
}
