//! Where a Session would pick up again when yap restarts (#11): its Working directory, and the
//! Conversation its Agent is in (ADR 0008). Kept up to date, so it's known when yap crashes.

use std::time::{Duration, Instant};

use super::prompt::{Queued, Running, command_line, running};
use super::{Session, Shared, working_dir_of};
use crate::agent::AgentState;
use crate::conversation::{self, Conversation};
use crate::saved::RestorePoint;

/// How often a Session looks at what runs in it.
const TICK: Duration = Duration::from_secs(1);

/// How often it asks for the Working directory when no mark says it may have changed: a Program
/// can change its own, and a shell without integration leaves no marks.
const DIR_INTERVAL: Duration = Duration::from_secs(5);

/// How often an Agent is asked for a Conversation it doesn't have yet, a `TICK` apart: one that
/// just started takes a moment.
const MAX_ASKS: u32 = 10;

impl Session {
    /// Where the Session's Terminal would pick up again.
    pub fn restore_point(&self) -> RestorePoint {
        self.shared.state().restore.clone()
    }

    /// What yap restarting into a new version would end in this Session, when you should be asked
    /// first: a working Agent (`claude, working`) or another Program (its command line). `None`
    /// at a shell's prompt, and for an Agent that isn't working, whose Conversation resumes (#11).
    pub fn stops_on_restart(&self) -> Option<String> {
        match running(&self.shared)? {
            Running::Agent { name } => {
                let working = self.overview().agent.is_some_and(|a| a.state == AgentState::Working);
                working.then(|| format!("{name}, working"))
            }
            Running::Program { name } => Some(self.shared.state().command.clone().unwrap_or(name)),
            Running::Prompt { .. } | Running::Shell { .. } => None,
        }
    }

    /// Resumes `conversation` once the shell is at its prompt, without sending the Agent anything.
    /// Does nothing for an Agent that yap has no adapter for, or in
    /// a shell without integration.
    pub fn resume(&self, conversation: &Conversation) {
        // Nothing is typed at a shell without integration (ADR 0003).
        if self.shared.integrated.is_none() {
            return;
        }
        let Some(words) = conversation.resume_command() else { return };
        let line = command_line(&self.shared, &words);
        {
            let mut state = self.shared.state();
            // It's what's saved until the Agent says otherwise, should yap quit before that.
            state.restore.conversation = Some(conversation.clone());
            state.queue.push_back(Queued::Run { line, watched: false });
        }
        self.shared.changed();
    }
}

/// What an Agent is asked about: a new answer may be due when any of it changes.
#[derive(PartialEq)]
struct Asked {
    leader: Option<u32>,
    state: Option<AgentState>,
    commands: u64,
}

/// Keeps the Session's restore point up to date until it ends. Runs on a thread of its own.
pub(super) fn keep_restore_point(shared: &Shared) {
    let mut asked = Asked { leader: None, state: None, commands: 0 };
    let mut asks_left = 0;
    let mut dir_at: Option<(Instant, u64)> = None;
    loop {
        let (state, commands, marks) = {
            let state = shared.changed.wait_timeout(shared.state(), TICK).unwrap_or_else(|e| e.into_inner()).0;
            if state.ended {
                return;
            }
            (state.agent.as_ref().map(|a| a.state), state.commands, state.marks)
        };
        if dir_at.is_none_or(|(at, then)| then != commands || at.elapsed() >= DIR_INTERVAL) {
            dir_at = Some((Instant::now(), commands));
            if let Some(dir) = shared.pid.and_then(working_dir_of) {
                shared.state().restore.dir = Some(dir);
            }
        }
        let leader = shared.foreground_leader();
        let now = Asked { leader, state, commands };
        if now != asked {
            asked = now;
            asks_left = MAX_ASKS;
        }
        if asks_left == 0 {
            continue;
        }
        asks_left -= 1;
        match running(shared) {
            Some(Running::Agent { name }) if conversation::resumes(&name) => {
                let Some(found) = leader.and_then(|leader| conversation::find(&name, leader, &shared.env)) else {
                    continue;
                };
                asks_left = 0;
                let mut state = shared.state();
                // It may have left while it was asked.
                if !(state.marks && state.at_prompt) {
                    state.restore.conversation = Some(found);
                }
            }
            // With marks, the shell's next prompt says the Agent left.
            Some(_) if !marks && shared.state().queue.is_empty() => {
                shared.state().restore.conversation = None;
                asks_left = 0;
            }
            _ => asks_left = 0,
        }
    }
}
