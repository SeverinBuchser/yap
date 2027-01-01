//! What a Session runs, and where a Prompt goes (issues #3 and #4): into the Agent that runs, to
//! the shell at its prompt to start one, or into the queue while another Program runs or the
//! Agent is blocked. The queue goes once the Session is free.

use std::time::{Duration, Instant};

use super::watched::{CommandEnd, Phase, Watched};
use super::{Session, SessionError, Shared};
use crate::agent::{is_agent, is_shell};
use crate::shell::{SEND_KEY, Shell};

/// How long yap waits for the shell to answer the send key: it answers at once unless it's busy
/// drawing its prompt.
const SHELL_ANSWER: Duration = Duration::from_secs(3);

/// How long an Agent that reports no state runs before the queue's Prompts go to it: enough for
/// Claude Code to draw its prompt, which drops what's typed before.
const AGENT_SETTLE: Duration = Duration::from_secs(2);

/// How often the queue looks again at a Session it waits on: the process name gives no signal when
/// it changes.
const QUEUE_TICK: Duration = Duration::from_millis(250);

/// What runs in a Session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Running {
    /// A shell with yap's integration waits at its prompt: a Prompt can start an Agent.
    Prompt { shell: String },
    /// A shell without the integration: yap can't tell whether you're typing at it.
    Shell { shell: String },
    /// An Agent runs.
    Agent { name: String },
    /// Another Program runs (`npm`, `vim`).
    Program { name: String },
}

impl Running {
    /// The name of what runs.
    pub fn name(&self) -> &str {
        match self {
            Self::Prompt { shell } | Self::Shell { shell } => shell,
            Self::Agent { name } | Self::Program { name } => name,
        }
    }
}

/// What became of a Prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sent {
    /// It was typed into the Agent.
    Typed { agent: String },
    /// The shell started the Agent with it.
    Started { agent: String },
    /// You're typing at the shell's prompt: nothing was sent.
    Typing { shell: String },
    /// It waits in the queue behind what runs (a Program, or an Agent that's blocked or has
    /// Prompts waiting already).
    Queued { behind: String },
    /// The shell has no integration, so yap can't tell whether you're typing: nothing was sent.
    NoIntegration { shell: String },
}

/// Something waiting in a Session's queue.
#[derive(Debug, Clone)]
pub(super) enum Queued {
    /// A Prompt, for the Agent that runs or for `agent` to start with.
    Prompt { text: String, agent: String },
    /// A command line for the shell to run at its prompt; `watched`, when its end is told
    /// (`Session::run_then`).
    Run { line: String, watched: bool },
}

/// How the shell answered the send key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ShellAnswer {
    Started,
    Typing,
    /// The line is filled; Enter runs it (bash).
    Ready,
}

impl Session {
    /// What runs in the Session right now: from the shell integration's marks first, and the name
    /// of the process in the foreground where they can't say. `None` once the Program has exited,
    /// or when the OS won't say.
    pub fn running(&self) -> Option<Running> {
        running(&self.shared)
    }

    /// Sends `text` as a Prompt (see `Sent`): typed into the Agent that runs, or, at the shell's
    /// prompt, given to `agent` as it starts. Behind a Program or a blocked Agent it waits in the
    /// queue, which sends it once they're done.
    pub fn send_prompt(&self, text: &str, agent: &str) -> Result<Sent, SessionError> {
        let shared = &self.shared;
        let running = running(shared).ok_or(SessionError::Unknown)?;
        let queued = {
            let mut state = shared.state();
            let wait = match &running {
                Running::Program { .. } => true,
                Running::Agent { .. } => state.blocked(),
                Running::Prompt { .. } | Running::Shell { .. } => false,
            };
            // Behind what waits already, so Prompts keep their order.
            let wait = wait || !state.queue.is_empty();
            if wait {
                state.queue.push_back(Queued::Prompt { text: text.to_owned(), agent: agent.to_owned() });
            }
            wait
        };
        if queued {
            shared.changed();
            return Ok(Sent::Queued { behind: running.name().to_owned() });
        }
        match running {
            Running::Agent { name } => {
                paste(shared, text)?;
                Ok(Sent::Typed { agent: name })
            }
            Running::Prompt { shell } => {
                let line = command_line(shared, &[agent, text]);
                match press_send(shared, &line, &shell)? {
                    ShellAnswer::Typing => Ok(Sent::Typing { shell }),
                    ShellAnswer::Started | ShellAnswer::Ready => Ok(Sent::Started { agent: agent.to_owned() }),
                }
            }
            Running::Shell { shell } => Ok(Sent::NoIntegration { shell }),
            // A Program always queues the Prompt, above.
            Running::Program { name } => Ok(Sent::Queued { behind: name }),
        }
    }

    /// Queues `line` for the shell to run at its prompt, as if typed there: what a new Terminal
    /// runs (`yap terminal --run`). It stays in the shell's history.
    pub fn run(&self, line: &str) {
        self.shared.state().queue.push_back(Queued::Run { line: line.to_owned(), watched: false });
        self.shared.changed();
    }

    /// The same as `run`, calling `then` once: when the shell shows its prompt again after the
    /// command started, or when the Session closes first. A shell without the integration never
    /// calls it (ADR 0021). For one command line per Session: a second replaces the first's `then`.
    pub(crate) fn run_then(&self, line: &str, then: impl FnOnce(CommandEnd) + Send + 'static) {
        {
            let mut state = self.shared.state();
            state.watched = Some(Watched::new(then));
            state.queue.push_back(Queued::Run { line: line.to_owned(), watched: true });
        }
        self.shared.changed();
        // The Program may have exited already.
        if self.shared.state().ended {
            self.shared.tell_command_end(true);
        }
    }

    /// Queues `text` as a Prompt that starts `agent` once the shell is at its prompt: a new
    /// Terminal sent a Prompt.
    pub fn start_agent(&self, text: &str, agent: &str) {
        self.shared.state().queue.push_back(Queued::Prompt { text: text.to_owned(), agent: agent.to_owned() });
        self.shared.changed();
    }

    /// Drops every Prompt waiting in the queue.
    pub fn cancel_queue(&self) {
        self.shared.state().queue.clear();
        self.shared.changed();
    }
}

pub(super) fn running(shared: &Shared) -> Option<Running> {
    let foreground = shared.foreground_name();
    let (marks, at_prompt, command) = {
        let state = shared.state();
        (state.marks, state.at_prompt, state.command.as_deref().and_then(first_word))
    };
    if let Some(name) = foreground.as_ref().filter(|name| is_agent(name)) {
        return Some(Running::Agent { name: name.clone() });
    }
    // An Agent run by a script or an interpreter (node) still names itself on the command line.
    if let Some(name) = command.as_ref().filter(|name| !at_prompt && is_agent(name)) {
        return Some(Running::Agent { name: name.clone() });
    }
    if marks && at_prompt {
        let shell = foreground.filter(|name| is_shell(name)).or_else(|| shell_name(shared));
        return Some(Running::Prompt { shell: shell? });
    }
    let foreground = foreground?;
    if is_shell(&foreground) {
        // The shell itself, before its first mark, or a shell started from it, which has no
        // integration. Between a command's mark and its process, the shell runs that command.
        let nested = command.as_ref().is_none_or(|name| is_shell(name));
        if !marks || nested {
            return Some(Running::Shell { shell: foreground });
        }
    }
    Some(Running::Program { name: command.unwrap_or(foreground) })
}

/// The name of the shell whose integration the Session reads.
fn shell_name(shared: &Shared) -> Option<String> {
    shared.integrated.as_ref().map(|i| i.shell.name().to_owned())
}

/// The name of the program a command line runs: its first word that isn't a variable assignment,
/// by its last part when it's a path.
fn first_word(line: &str) -> Option<String> {
    let word = line.split_whitespace().find(|w| !w.contains('=') || w.starts_with('='))?;
    let name = word.rsplit('/').next().unwrap_or(word);
    (!name.is_empty()).then(|| name.to_owned())
}

/// `words` as a command line for the Session's shell (POSIX quoting without integration).
pub(super) fn command_line(shared: &Shared, words: &[&str]) -> String {
    shared.integrated.as_ref().map_or(Shell::Zsh, |i| i.shell).command_line(words)
}

/// The command line the shell runs for `queued`: the Agent started with the Prompt, or the line.
fn line_of(shared: &Shared, queued: &Queued) -> String {
    match queued {
        Queued::Prompt { text, agent } => command_line(shared, &[agent, text]),
        Queued::Run { line, .. } => line.clone(),
    }
}

/// Types `text` into the Agent as one paste, bracketed when it asked for that so its newlines
/// don't send it early, and sends it with Enter.
fn paste(shared: &Shared, text: &str) -> Result<(), SessionError> {
    let bracketed = shared.state().bracketed_paste;
    if bracketed {
        shared.write(format!("\x1b[200~{text}\x1b[201~").as_bytes())?;
    } else {
        shared.write(text.as_bytes())?;
    }
    shared.write(b"\r")
}

/// Hands `line` to the shell at its prompt: writes it to the prompt file and presses the send key,
/// and waits for the shell's answer.
fn press_send(shared: &Shared, line: &str, shell: &str) -> Result<ShellAnswer, SessionError> {
    let Some(file) = shared.integrated.as_ref().map(|i| &i.prompt_file) else {
        return Err(SessionError::NoAnswer(shell.to_owned()));
    };
    write_private(file, line).map_err(|e| SessionError::PromptFile(e.to_string()))?;
    {
        let mut state = shared.state();
        state.answer = None;
        state.asking = true;
    }
    let answer = shared.write(SEND_KEY).map(|()| {
        let state = shared.state();
        let (mut state, _) = shared
            .changed
            .wait_timeout_while(state, SHELL_ANSWER, |s| s.answer.is_none() && !s.ended)
            .unwrap_or_else(|e| e.into_inner());
        state.asking = false;
        state.answer.take()
    });
    let answer = answer?.ok_or_else(|| {
        // Best effort: the shell never read it, and it mustn't run later by surprise.
        let _ = std::fs::remove_file(file);
        SessionError::NoAnswer(shell.to_owned())
    })?;
    if answer == ShellAnswer::Ready {
        shared.write(b"\r")?;
    }
    Ok(answer)
}

/// Writes `text` to `file`, readable only by you: it holds your Prompt.
pub(super) fn write_private(file: &std::path::Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;

    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(file)?
        .write_all(text.as_bytes())
}

/// Works through the Session's queue until it ends: sends what waits once the Session is free.
/// Runs on a thread of its own.
pub(super) fn work_through_queue(shared: &Shared) {
    loop {
        {
            let state = shared.state();
            let state = if state.queue.is_empty() {
                shared.changed.wait_while(state, |s| s.queue.is_empty() && !s.ended).unwrap_or_else(|e| e.into_inner())
            } else {
                shared.changed.wait_timeout(state, QUEUE_TICK).unwrap_or_else(|e| e.into_inner()).0
            };
            if state.ended {
                return;
            }
            if state.queue.is_empty() {
                continue;
            }
        }
        send_queued(shared);
        shared.changed();
    }
}

/// Sends what the Session is free to take from the front of its queue.
fn send_queued(shared: &Shared) {
    let Some(running) = running(shared) else { return };
    let mut state = shared.state();
    if matches!(running, Running::Agent { .. }) {
        state.agent_since.get_or_insert_with(Instant::now);
    } else {
        state.agent_since = None;
    }
    match running {
        Running::Agent { .. } => {
            // An Agent that reported its state is up; one that doesn't gets time to start.
            let up = state.agent.is_some() || state.agent_since.is_some_and(|t| t.elapsed() >= AGENT_SETTLE);
            if !up || state.blocked() {
                return;
            }
            // A shell that leaves no marks never runs its command lines: Prompts don't wait for them.
            if !state.marks {
                state.queue.retain(|queued| matches!(queued, Queued::Prompt { .. }));
            }
            let mut prompts = Vec::new();
            while let Some(Queued::Prompt { text, .. }) = state.queue.front() {
                prompts.push(text.clone());
                state.queue.pop_front();
            }
            drop(state);
            for text in prompts {
                // Best effort: the Session has ended if its input is gone.
                let _ = paste(shared, &text);
            }
        }
        Running::Prompt { shell } if !state.typing_hold => {
            let Some(next) = state.queue.pop_front() else { return };
            // Before the key, as the command's mark is the shell's answer to it.
            let watched = matches!(next, Queued::Run { watched: true, .. });
            if watched {
                state.watch(Phase::Sent);
            }
            drop(state);
            let answer = press_send(shared, &line_of(shared, &next), &shell);
            if watched && !matches!(answer, Ok(ShellAnswer::Started | ShellAnswer::Ready)) {
                shared.state().watch(Phase::Queued);
            }
            match answer {
                Ok(ShellAnswer::Started | ShellAnswer::Ready) => {}
                // You're typing: it waits for the line you're on to run.
                Ok(ShellAnswer::Typing) => {
                    let mut state = shared.state();
                    state.typing_hold = true;
                    state.queue.push_front(next);
                }
                Err(e) => {
                    eprintln!("yap: {e}; the queue tries again");
                    shared.state().queue.push_front(next);
                }
            }
        }
        // A shell without integration decides nothing about its line, so nothing is typed at it
        // (ADR 0003): the queue waits for an Agent or for a prompt with marks.
        Running::Prompt { .. } | Running::Shell { .. } | Running::Program { .. } => {}
    }
}
