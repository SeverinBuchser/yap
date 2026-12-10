//! Seam A: what a restart into a new version asks first, from what runs in the Terminals (real zsh
//! with its integration in a real PTY, and a fake `claude`), and the once-per-version announcement.

mod common;

use common::Folder;
use common::session::{Home, Running, wait_until};
use yap_core::update::{Announced, restart_warning};
use yap_core::{AgentState, Program, Running as Runs, ShellIntegration};

fn terminal(home: &Home) -> Running {
    let integration = ShellIntegration::install(&home.path().join("integration")).unwrap();
    let running = Running::start(&home.program(Program::new("/bin/zsh").arg("-l")).with_integration(&integration));
    wait_until(|| matches!(running.session.running(), Some(Runs::Prompt { .. })), "zsh never reached its prompt");
    running
}

#[test]
fn a_restart_names_each_terminal_that_would_stop() {
    let stopping = [(2, "claude, working".to_owned()), (3, "npm run dev".to_owned())];

    let warning = restart_warning(&stopping);

    assert_eq!(warning.as_deref(), Some("Terminal 2 (claude, working) and Terminal 3 (npm run dev) will stop."));
}

#[test]
fn a_restart_lists_three_terminals_with_commas() {
    let stopping = [(1, "vim".to_owned()), (2, "claude, working".to_owned()), (4, "make".to_owned())];

    let warning = restart_warning(&stopping);

    assert_eq!(
        warning.as_deref(),
        Some("Terminal 1 (vim), Terminal 2 (claude, working) and Terminal 4 (make) will stop.")
    );
}

#[test]
fn a_restart_asks_nothing_when_no_terminal_would_lose_anything() {
    assert_eq!(restart_warning(&[]), None);
}

#[test]
fn a_shell_at_its_prompt_stops_nothing() {
    let home = Home::new();
    let running = terminal(&home);

    assert_eq!(running.session.stops_on_restart(), None);
}

#[test]
fn a_program_is_named_by_its_command_line() {
    let home = Home::new();
    let running = terminal(&home);

    running.session.write(b"tail -f /dev/null\r").unwrap();

    wait_until(
        || running.session.stops_on_restart().is_some(),
        "the Session never reported that the Program would stop",
    );
    assert_eq!(running.session.stops_on_restart().as_deref(), Some("tail -f /dev/null"));
}

#[test]
fn a_working_agent_is_named_with_its_state() {
    let home = Home::new();
    let running = terminal(&home);
    running.session.write(b"claude\r").unwrap();
    running.wait_for_output("claude started with:");

    running.session.write(b"report state=working\r").unwrap();

    wait_until(
        || running.session.overview().agent.is_some_and(|a| a.state == AgentState::Working),
        "the Agent never worked",
    );
    assert_eq!(running.session.stops_on_restart().as_deref(), Some("claude, working"));
}

#[test]
fn an_agent_that_is_not_working_stops_nothing() {
    let home = Home::new();
    let running = terminal(&home);
    running.session.write(b"claude\r").unwrap();
    running.wait_for_output("claude started with:");

    running.session.write(b"report state=idle\r").unwrap();

    wait_until(
        || running.session.overview().agent.is_some_and(|a| a.state == AgentState::Idle),
        "the Agent never went idle",
    );
    // Its Conversation resumes after the restart (#11).
    assert_eq!(running.session.stops_on_restart(), None);
}

#[test]
fn each_version_is_announced_once() {
    let mut announced = Announced::default();
    let (v1, v2) = ("0.2.0".parse().unwrap(), "0.3.0".parse().unwrap());

    let told =
        [announced.first_time(&v1), announced.first_time(&v1), announced.first_time(&v2), announced.first_time(&v2)];

    assert_eq!(told, [true, false, true, false]);
}

#[test]
fn a_version_announced_before_a_relaunch_is_not_announced_again() {
    let folder = Folder::new();
    let (v1, v2) = ("0.2.0".parse().unwrap(), "0.3.0".parse().unwrap());
    assert!(Announced::stored_in(folder.path()).first_time(&v1));

    let mut relaunched = Announced::stored_in(folder.path());

    assert!(!relaunched.first_time(&v1));
    assert!(relaunched.first_time(&v2));
}
