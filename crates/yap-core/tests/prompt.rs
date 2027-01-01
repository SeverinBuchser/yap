//! Seam A: what a Session runs, and where a Prompt goes, with real zsh, bash and fish and
//! their shell integration in a real PTY, and a fake `claude` on `PATH`.

mod common;

use common::session::{Home, Running, binds_keys, installed, wait_until};
use yap_core::{Program, Running as Runs, Sent, ShellIntegration};

/// A zsh with yap's shell integration, in `home`, waiting at its prompt.
fn zsh(home: &Home, integration: &ShellIntegration) -> Running {
    shell(home, integration, "/bin/zsh")
}

/// The shell at `path` with yap's shell integration, in `home`, waiting at its prompt.
fn shell(home: &Home, integration: &ShellIntegration, path: &str) -> Running {
    // fish 4 waits for the terminal to answer what it asks, as xterm.js does and a test can't.
    let program = home.program(Program::new(path).arg("-l")).env("fish_features", "no-query-term");
    let running = Running::start(&program.with_integration(integration));
    wait_until(
        || running.session.running().is_some_and(|r| matches!(r, Runs::Prompt { .. })),
        &format!("{path} never reached its prompt"),
    );
    running
}

fn integration(home: &Home) -> ShellIntegration {
    ShellIntegration::install(&home.path().join("integration")).unwrap()
}

#[test]
fn a_shell_with_integration_is_at_its_prompt_until_it_runs_a_command() {
    let home = Home::new();
    let running = zsh(&home, &integration(&home));

    running.session.write(b"sleep 30\r").unwrap();

    let session = &running.session;
    wait_until(
        || session.running() == Some(Runs::Program { name: "sleep".into() }),
        &format!("sleep was never the Program running: {:?}", session.running()),
    );
}

#[test]
fn a_prompt_at_the_shell_prompt_starts_the_agent_with_it() {
    let home = Home::new();
    let running = zsh(&home, &integration(&home));

    let sent = running.session.send_prompt("fix the bug", "claude").unwrap();

    assert_eq!(sent, Sent::Started { agent: "claude".into() });
    running.wait_for_output("claude started with: fix the bug");
}

#[test]
fn a_prompt_reaches_the_agent_word_for_word_whatever_it_quotes() {
    let home = Home::new();
    let running = zsh(&home, &integration(&home));
    let prompt = r#"it's "$HOME" `date` \n; rm -rf /"#;

    running.session.send_prompt(prompt, "claude").unwrap();

    running.wait_for_output(&format!("claude started with: {prompt}"));
}

#[test]
fn a_prompt_to_a_running_agent_is_typed_into_it() {
    let home = Home::new();
    let running = zsh(&home, &integration(&home));
    running.session.write(b"claude\r").unwrap();
    running.wait_for_output("claude started with:");

    let sent = running.session.send_prompt("hello there", "claude").unwrap();

    assert_eq!(sent, Sent::Typed { agent: "claude".into() });
    running.wait_for_output("claude got: hello there");
}

#[test]
fn nothing_is_sent_while_you_type_at_the_shell_prompt() {
    let home = Home::new();
    let running = zsh(&home, &integration(&home));
    running.session.write(b"echo half-typed").unwrap();
    running.wait_for_output("echo half-typed");

    let sent = running.session.send_prompt("fix the bug", "claude").unwrap();

    assert_eq!(sent, Sent::Typing { shell: "zsh".into() });
    running.session.write(b"\r").unwrap();
    // What the command printed follows the mark of its start.
    running.wait_for_output("\x07half-typed");
    assert!(!running.output().contains("claude started"), "the Agent started over what was typed");
}

#[test]
fn a_shell_without_integration_takes_no_prompt() {
    let home = Home::new();
    let running = Running::start(&home.program(Program::new("/bin/zsh").arg("-f")));
    let session = &running.session;
    wait_until(|| session.running().is_some(), "zsh never ran");

    let sent = session.send_prompt("fix the bug", "claude").unwrap();

    assert_eq!(sent, Sent::NoIntegration { shell: "zsh".into() });
}

#[test]
fn the_integration_still_reads_your_own_zsh_startup_files() {
    let home = Home::new();
    home.folder.write(".zshenv", "export FROM_ZSHENV=env-was-read\n");
    home.folder.write(".zshrc", "PS1='$ '\nalias said='echo rc-was-read'\n");
    let running = zsh(&home, &integration(&home));

    running.session.write(b"said; echo $FROM_ZSHENV\r").unwrap();

    running.wait_for_output("rc-was-read");
    running.wait_for_output("env-was-read");
}

#[test]
fn a_prompt_to_a_running_program_waits_and_starts_the_agent_when_it_exits() {
    let home = Home::new();
    let running = zsh(&home, &integration(&home));
    running.session.write(b"cat\r").unwrap();
    let session = &running.session;
    wait_until(|| session.running() == Some(Runs::Program { name: "cat".into() }), "cat never ran");

    let first = session.send_prompt("first", "claude").unwrap();
    let second = session.send_prompt("second", "claude").unwrap();
    session.write(b"\x04").unwrap();

    assert_eq!(first, Sent::Queued { behind: "cat".into() });
    assert_eq!(second, Sent::Queued { behind: "cat".into() });
    running.wait_for_output("claude started with: first");
    running.wait_for_output("claude got: second");
}

#[test]
fn cancelling_the_queue_drops_its_prompts() {
    let home = Home::new();
    let running = zsh(&home, &integration(&home));
    running.session.write(b"cat\r").unwrap();
    let session = &running.session;
    wait_until(|| session.running() == Some(Runs::Program { name: "cat".into() }), "cat never ran");
    session.send_prompt("first", "claude").unwrap();
    wait_until(|| running.overviews().last().is_some_and(|s| s.queued == 1), "the queue never showed");

    session.cancel_queue();
    session.write(b"\x04").unwrap();

    wait_until(|| running.overviews().last().is_some_and(|s| s.queued == 0), "the queue never emptied");
    running.wait_for_output_times("$ ", 2);
    assert!(!running.output().contains("claude started"), "a cancelled Prompt still started the Agent");
}

#[test]
fn a_new_shell_runs_the_command_it_was_given_once_at_its_prompt() {
    let home = Home::new();
    let running =
        Running::start(&home.program(Program::new("/bin/zsh").arg("-l")).with_integration(&integration(&home)));

    running.session.run("echo ran-at-start");

    running.wait_for_output("\x07ran-at-start");
}

/// fish's path, or `None` with a note: it isn't on every development machine. CI has it, fish 3 on
/// Linux and fish 4 on macOS.
fn fish() -> Option<String> {
    let fish = installed("fish");
    if fish.is_none() {
        eprintln!("skipped: fish isn't installed");
    }
    fish
}

#[test]
fn a_prompt_at_fishs_prompt_starts_the_agent_with_it() {
    let Some(fish) = fish() else { return };
    let home = Home::new();
    let running = shell(&home, &integration(&home), &fish);

    let sent = running.session.send_prompt("fix the bug", "claude").unwrap();

    assert_eq!(sent, Sent::Started { agent: "claude".into() });
    running.wait_for_output("claude started with: fix the bug");
}

#[test]
fn nothing_is_sent_while_you_type_at_fishs_prompt() {
    let Some(fish) = fish() else { return };
    let home = Home::new();
    let running = shell(&home, &integration(&home), &fish);
    running.session.write(b"echo half-typed").unwrap();

    let sent = running.session.send_prompt("fix the bug", "claude").unwrap();

    assert_eq!(sent, Sent::Typing { shell: "fish".into() });
    assert!(!running.output().contains("claude started"), "the Agent started over what was typed");
}

#[test]
fn a_prompt_at_bashs_prompt_starts_the_agent_with_it() {
    let Some(bash) = installed("bash").filter(|path| binds_keys(path)) else {
        eprintln!("skipped: no bash 4 or later is installed");
        return;
    };
    let home = Home::new();
    let running = shell(&home, &integration(&home), &bash);

    let sent = running.session.send_prompt("fix the bug", "claude").unwrap();

    assert_eq!(sent, Sent::Started { agent: "claude".into() });
    running.wait_for_output("claude started with: fix the bug");
}
