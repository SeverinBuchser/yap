//! Seam A: an Agent's state, as it reports it through OSC 7501 in a real PTY, and what yap makes of
//! it: the overview of its Session, and the Prompts that wait while it's blocked.

mod common;

use common::session::{Home, Running, sh, wait_until};
use yap_core::{AgentReport, AgentState, Overview, Program, Running as Runs, Sent, ShellIntegration};

/// A fake `claude` started from zsh with the integration, waiting for lines.
fn claude(home: &Home) -> Running {
    let integration = ShellIntegration::install(&home.path().join("integration")).unwrap();
    let running = Running::start(&home.program(Program::new("/bin/zsh").arg("-l")).with_integration(&integration));
    let session = &running.session;
    wait_until(|| matches!(session.running(), Some(Runs::Prompt { .. })), "zsh never reached its prompt");
    session.write(b"claude\r").unwrap();
    running.wait_for_output("claude started with:");
    running
}

fn report(running: &Running, pairs: &str) {
    running.session.write(format!("report {pairs}\r").as_bytes()).unwrap();
}

fn wait_for_state(running: &Running, state: Option<AgentState>) {
    let session = &running.session;
    wait_until(
        || session.overview().agent.map(|a| a.state) == state,
        &format!("the Agent state never became {state:?}"),
    );
}

#[test]
fn an_agent_that_asks_hears_that_the_terminal_takes_its_reports() {
    let running = Running::start(&sh(
        r"stty -icanon -echo; printf '\033]7501;?\007'; dd bs=1 count=10 2>/dev/null | od -An -tx1 | tr -s ' '",
    ));

    running.wait_for_output("1b 5d 37 35 30 31 3b 3f 1b 5c");
}

#[test]
fn what_an_agent_reports_becomes_its_agent_state() {
    let home = Home::new();
    let running = claude(&home);

    // "May I edit auth.rs?" in base64.
    report(&running, "state=blocked:kind=permission:app=claude-code:msg=TWF5IEkgZWRpdCBhdXRoLnJzPw==");

    wait_for_state(&running, Some(AgentState::Blocked));
    let expected = AgentReport {
        state: AgentState::Blocked,
        kind: Some("permission".into()),
        app: Some("claude-code".into()),
        message: Some("May I edit auth.rs?".into()),
    };
    assert_eq!(running.session.overview().agent, Some(expected.clone()));
    wait_until(
        || {
            running.overviews().last()
                == Some(&Overview { agent: Some(expected.clone()), queued: 0, reload_waits: false })
        },
        "the new overview was never reported",
    );
}

#[test]
fn a_report_whose_message_holds_a_control_character_is_ignored() {
    let home = Home::new();
    let running = claude(&home);
    report(&running, "state=working");
    wait_for_state(&running, Some(AgentState::Working));

    // A line break, in base64.
    report(&running, "state=blocked:msg=Cg==");
    report(&running, "state=done");

    wait_for_state(&running, Some(AgentState::Done));
    assert!(
        !running.overviews().iter().any(|s| s.agent.as_ref().is_some_and(|a| a.state == AgentState::Blocked)),
        "the broken report was applied"
    );
}

#[test]
fn a_done_agent_turns_idle_once_you_have_seen_it() {
    let home = Home::new();
    let running = claude(&home);
    report(&running, "state=done");
    wait_for_state(&running, Some(AgentState::Done));

    running.session.seen();

    wait_for_state(&running, Some(AgentState::Idle));
}

#[test]
fn the_shells_next_prompt_ends_what_the_agent_was_doing() {
    let home = Home::new();
    let running = claude(&home);
    report(&running, "state=working");
    wait_for_state(&running, Some(AgentState::Working));

    running.session.write(b"\x04").unwrap();

    wait_for_state(&running, None);
}

#[test]
fn a_prompt_to_a_blocked_agent_waits_until_it_works_again() {
    let home = Home::new();
    let running = claude(&home);
    report(&running, "state=blocked:kind=permission");
    wait_for_state(&running, Some(AgentState::Blocked));

    let sent = running.session.send_prompt("and the tests", "claude").unwrap();
    assert_eq!(sent, Sent::Queued { behind: "claude".into() });
    report(&running, "state=working");

    running.wait_for_output("claude got: and the tests");
}

#[test]
fn an_agent_waiting_for_a_reply_is_blocked_until_the_wait_ends() {
    let home = Home::new();
    let running = claude(&home);
    report(&running, "state=working");
    wait_for_state(&running, Some(AgentState::Working));

    let wait = running.session.wait_for_reply("Is this login flow what you want?");

    let agent = running.session.overview().agent.unwrap();
    assert_eq!((agent.state, agent.kind.as_deref()), (AgentState::Blocked, Some("reply")));
    assert_eq!(agent.message.as_deref(), Some("Is this login flow what you want?"));
    drop(wait);
    wait_for_state(&running, Some(AgentState::Working));
}
