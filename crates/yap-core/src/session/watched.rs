//! A command line a Session runs and tells the end of, once, from Shell integration's marks (ADR
//! 0021): the Backend that opened a Terminal hears it.

use super::{Shared, State};
use crate::shell::Shell;

/// How a watched command line ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommandEnd {
    /// The shell showed its prompt again after the command started, however it went.
    Ended,
    /// The Session closed first.
    Closed,
}

/// How far a watched command line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    /// It waits in the queue.
    Queued,
    /// yap handed it to the shell: the next command the shell starts is it.
    Sent,
    /// The shell runs it.
    Started,
    /// The shell showed its prompt after it.
    Over,
}

/// A command line whose end is told.
pub(super) struct Watched {
    phase: Phase,
    then: Box<dyn FnOnce(CommandEnd) + Send>,
}

impl Watched {
    pub(super) fn new(then: impl FnOnce(CommandEnd) + Send + 'static) -> Self {
        Self { phase: Phase::Queued, then: Box::new(then) }
    }
}

impl State {
    /// Moves the watched command line, if its end is still to be told, to `phase`.
    pub(super) fn watch(&mut self, phase: Phase) {
        if let Some(watched) = &mut self.watched {
            watched.phase = phase;
        }
    }

    /// The shell started a command.
    pub(super) fn watched_command(&mut self) {
        if self.watched.as_ref().is_some_and(|w| w.phase == Phase::Sent) {
            self.watch(Phase::Started);
        }
    }

    /// The shell shows its prompt.
    pub(super) fn watched_prompt(&mut self) {
        if self.watched.as_ref().is_some_and(|w| w.phase == Phase::Started) {
            self.watch(Phase::Over);
        }
    }
}

impl Shared {
    /// Tells how the watched command line ended, if it did: its command is over, or, with `closed`,
    /// the Session closes. Call it without holding the state.
    pub(super) fn tell_command_end(&self, closed: bool) {
        let (watched, end) = {
            let mut state = self.state();
            let over = state.watched.as_ref().is_some_and(|w| w.phase == Phase::Over);
            if !over && !closed {
                return;
            }
            // A shell without the integration tells nothing, not even that it closed. macOS's own
            // bash reads yap's script but is too old to leave marks, so bash has to have left one.
            let speaks = self.integrated.as_ref().is_some_and(|i| i.shell != Shell::Bash || state.marks);
            let Some(watched) = state.watched.take().filter(|_| speaks) else { return };
            (watched, if over { CommandEnd::Ended } else { CommandEnd::Closed })
        };
        (watched.then)(end);
    }
}
