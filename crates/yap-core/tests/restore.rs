//! Seam A: where a Session would pick up again, with real zsh, the shell integration and a fake
//! `claude` that lists its Conversation; and resuming it in a new Session.

mod common;

use common::session::{Home, Running, wait_until};
use yap_core::{Conversation, Program, Running as Runs, ShellIntegration};

/// zsh with the integration, at its prompt.
fn zsh(home: &Home) -> Running {
    let integration = ShellIntegration::install(&home.path().join("integration")).unwrap();
    let program = home.program(Program::new("/bin/zsh").arg("-l")).cwd(home.path()).with_integration(&integration);
    let running = Running::start(&program);
    wait_until(|| matches!(running.session.running(), Some(Runs::Prompt { .. })), "zsh never reached its prompt");
    running
}

fn claude(id: &str) -> Conversation {
    Conversation { agent: "claude".into(), id: id.into() }
}

fn wait_for_conversation(running: &Running, id: Option<&str>) {
    let expected = id.map(claude);
    wait_until(
        || running.session.restore_point().conversation == expected,
        &format!("the Conversation never became {id:?}"),
    );
}

#[test]
fn a_terminal_picks_up_in_the_folder_it_was_last_in() {
    let home = Home::new();
    home.folder.write("deep/x", "");
    let running = zsh(&home);

    running.session.write(b"cd deep\r").unwrap();

    let deep = home.path().join("deep");
    wait_until(|| running.session.restore_point().dir.as_ref() == Some(&deep), "the folder never followed cd");
}

#[test]
fn a_terminal_running_claude_picks_up_its_conversation() {
    let home = Home::new();
    let running = zsh(&home);

    running.session.write(b"claude\r").unwrap();

    wait_for_conversation(&running, Some("first"));
}

#[test]
fn a_new_conversation_is_known_once_the_agent_state_changes() {
    let home = Home::new();
    let running = zsh(&home);
    running.session.write(b"claude\r").unwrap();
    wait_for_conversation(&running, Some("first"));

    running.session.write(b"conversation second\rreport state=working\r").unwrap();

    wait_for_conversation(&running, Some("second"));
}

#[test]
fn back_at_the_shells_prompt_there_is_no_conversation() {
    let home = Home::new();
    let running = zsh(&home);
    running.session.write(b"claude\r").unwrap();
    wait_for_conversation(&running, Some("first"));

    running.session.write(b"\x04").unwrap();

    wait_for_conversation(&running, None);
}

#[test]
fn a_conversation_is_resumed_in_the_shell_and_saved_until_it_runs() {
    let home = Home::new();
    let running = zsh(&home);

    running.session.resume(&claude("old-one"));

    assert_eq!(running.session.restore_point().conversation, Some(claude("old-one")));
    running.wait_for_output("claude started with: --resume old-one");
}

#[test]
fn a_conversation_that_cant_be_resumed_leaves_you_at_the_shells_prompt() {
    let home = Home::new();
    let running = zsh(&home);

    running.session.resume(&claude("no-such-conversation"));

    running.wait_for_output("no conversation found");
    wait_for_conversation(&running, None);
    wait_until(|| matches!(running.session.running(), Some(Runs::Prompt { .. })), "zsh never came back");
}

#[test]
fn an_agent_without_an_adapter_isnt_resumed() {
    let home = Home::new();
    let running = zsh(&home);

    running.session.resume(&Conversation { agent: "codex".into(), id: "x".into() });
    running.session.resume(&claude("--dangerously-skip-permissions"));

    assert_eq!((running.session.restore_point().conversation, running.session.overview().queued), (None, 0));
}

#[test]
fn nothing_is_resumed_in_a_shell_without_integration() {
    let home = Home::new();
    let running = Running::start(&home.program(Program::new("/bin/sh")).cwd(home.path()));

    running.session.resume(&claude("old-one"));

    assert_eq!(running.session.overview().queued, 0);
}
