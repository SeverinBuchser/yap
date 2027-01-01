//! The Plugins' Cards that are open: each is in a window, may link its Plugin to the command that
//! waits on it, and may have a Backend beside it (ADR 0013), which its Frontend and the command line
//! talk to instead of each other.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};

use super::backend::{Backend, Exit, Line, Program, TerminalLine};
use super::{Plugin, PluginError, PluginHost};
use crate::reply::Reply;
use crate::session::{CommandEnd, Session};
use crate::windows::WindowId;

/// What reaches the command waiting on a Plugin's Card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginEvent {
    /// The Plugin sent a message: its Frontend, or its Backend.
    Message(serde_json::Value),
    /// The Plugin responded: the end.
    Response(serde_json::Value),
    /// The Card closed without a response: the end.
    Closed,
    /// You replied in the Card's reply bar (ADR 0016): the end for the command, which prints it. The
    /// Card stays open, with no command behind it.
    Replied(Reply),
}

/// A Card's Backend.
enum Beside {
    /// Its Plugin has none.
    Nothing,
    /// Not started yet: it starts once the Card's Frontend has loaded. What reached it meanwhile
    /// waits, after its input.
    Waiting { words: Vec<String>, folder: Option<PathBuf>, early: Vec<(&'static str, serde_json::Value)> },
    /// Running: what reaches the Card goes to it.
    Running(Arc<Backend>),
    /// It ended: the Card stays, showing why, until you close it.
    Ended,
}

/// A Plugin's Card that is open.
struct Card {
    window: WindowId,
    plugin: String,
    /// The command waiting on it, if one does.
    waiting: Option<Sender<PluginEvent>>,
    beside: Beside,
    /// The Workspace its Backend last heard of, so it hears again only when it changed.
    workspace: Option<serde_json::Value>,
    /// Its Plugin's settings as it last heard them (ADR 0020).
    settings: Option<serde_json::Value>,
    /// The `id`s of the Terminals its Backend asked to hear of that the window has yet to open,
    /// by what the window is handed for each (ADR 0021).
    asked: HashMap<u64, String>,
}

/// A Card that has ended while its Backend is still stopping: what the Backend writes until it
/// exits still reaches the command that waits.
struct Ending {
    waiting: Option<Sender<PluginEvent>>,
}

/// The Cards, open and ending.
#[derive(Default)]
struct State {
    open: HashMap<u64, Card>,
    ending: HashMap<u64, Ending>,
}

/// What the Cards and their Backends' threads share: a Backend's line or exit reaches the Cards
/// through it.
#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    host: OnceLock<Arc<dyn PluginHost>>,
}

impl Shared {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Calls `f` with the host, if there is one yet: before there is, no window can show a Card.
    fn host(&self, f: impl FnOnce(&dyn PluginHost)) {
        if let Some(host) = self.host.get() {
            f(host.as_ref());
        }
    }
}

#[derive(Default)]
pub(super) struct Cards {
    /// Numbers the Cards, and the Terminals their Backends hear of.
    next: Arc<AtomicU64>,
    shared: Arc<Shared>,
}

/// What to do once the lock is let go: the host isn't called while it's held.
enum After {
    Nothing,
    ToFrontend(WindowId, serde_json::Value),
    End(WindowId, Option<Arc<Backend>>),
    Failed(WindowId, String),
    Terminal(WindowId, String, Option<u64>),
}

impl Cards {
    pub(super) fn set_host(&self, host: Arc<dyn PluginHost>) {
        // Set once, as the app starts; a second host is a mistake that changes nothing.
        let _ = self.shared.host.set(host);
    }

    /// Opens a Card of `plugin` in `window`, its Backend's first lines being `input` and whether a
    /// command waits on it.
    pub(super) fn open(
        &self,
        window: WindowId,
        wait: bool,
        plugin: &Plugin,
        input: serde_json::Value,
    ) -> (u64, Option<Receiver<PluginEvent>>) {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let beside = match plugin.backend() {
            Some(words) => Beside::Waiting {
                words: words.to_vec(),
                folder: plugin.folder().map(PathBuf::from),
                early: vec![("input", input), ("waiting", wait.into())],
            },
            None => Beside::Nothing,
        };
        let (waiting, receiver) = match wait {
            true => {
                let (sender, receiver) = mpsc::channel();
                (Some(sender), Some(receiver))
            }
            false => (None, None),
        };
        let card = Card {
            window,
            plugin: plugin.name.clone(),
            waiting,
            beside,
            workspace: None,
            settings: None,
            asked: HashMap::new(),
        };
        self.shared.state().open.insert(id, card);
        (id, receiver)
    }

    /// Card `id`'s Frontend has loaded: its Backend starts, with `yap` as yap's own binary.
    pub(super) fn ready(&self, id: u64, yap: &std::path::Path) {
        let mut state = self.shared.state();
        let Some(card) = state.open.get_mut(&id) else { return };
        // Already started, or it has none: a Frontend that loads again changes nothing.
        if !matches!(card.beside, Beside::Waiting { .. }) {
            return;
        }
        let Beside::Waiting { words, folder, early } = std::mem::replace(&mut card.beside, Beside::Ended) else {
            return;
        };
        let (shared, again) = (Arc::clone(&self.shared), Arc::clone(&self.shared));
        let next = Arc::clone(&self.next);
        let program = Program { words: &words, folder: folder.as_deref(), yap, plugin: &card.plugin };
        let started =
            Backend::start(&program, move |line| heard(&shared, &next, id, line), move |exit| exited(&again, id, exit));
        match started {
            Ok(backend) => {
                let mut early = early;
                if let Some(settings) = &card.settings {
                    // After the `workspace` line (ADR 0020), which follows `input` and `waiting`.
                    let after = early.iter().position(|(from, _)| *from == "workspace").map_or(2, |at| at + 1);
                    early.insert(after.min(early.len()), ("settings", settings.clone()));
                }
                for (from, message) in early {
                    backend.write(from, Some(message));
                }
                card.beside = Beside::Running(Arc::new(backend));
            }
            Err(why) => {
                let window = card.window;
                drop(state);
                self.shared.host(|host| host.backend_failed(window, id, why.to_string()));
            }
        }
    }

    /// Runs `line` in the new Terminal `session`. With `hears`, what `open_terminal` was handed for
    /// it, the Card that asked hears once how the command ended, if it's still open then.
    pub(super) fn run_in_terminal(&self, session: &Session, line: &str, hears: Option<u64>) {
        let asked = hears.and_then(|hears| {
            let mut state = self.shared.state();
            state.open.iter_mut().find_map(|(card, c)| c.asked.remove(&hears).map(|id| (*card, id)))
        });
        let Some((card, id)) = asked else { return session.run(line) };
        let shared = Arc::clone(&self.shared);
        session.run_then(line, move |end| tell_terminal(&shared, card, &id, end));
    }

    /// Hands what `from` sent to Card `id`'s Backend, when it has one; `Ok(false)` when it hasn't.
    fn to_backend(&self, id: u64, from: &'static str, message: &serde_json::Value) -> Result<bool, PluginError> {
        let mut state = self.shared.state();
        let card = state.open.get_mut(&id).ok_or(PluginError::NoCard(id))?;
        match &mut card.beside {
            Beside::Nothing => Ok(false),
            Beside::Waiting { early, .. } => {
                early.push((from, message.clone()));
                Ok(true)
            }
            Beside::Running(backend) => {
                backend.write(from, Some(message.clone()));
                Ok(true)
            }
            // Nothing listens any more; the Card shows why.
            Beside::Ended => Ok(true),
        }
    }

    /// Tells Card `id`'s Backend, if it has one, the Workspace of its window, `window`, when it
    /// changed since it last heard. A Card of another window hears nothing.
    pub(super) fn tell_workspace(&self, window: WindowId, id: u64, workspace: serde_json::Value) {
        {
            let mut state = self.shared.state();
            let Some(card) = state.open.get_mut(&id).filter(|c| c.window == window) else { return };
            if matches!(card.beside, Beside::Nothing) || card.workspace.as_ref() == Some(&workspace) {
                return;
            }
            card.workspace = Some(workspace.clone());
        }
        // The Card is open: it was just found.
        let _ = self.to_backend(id, "workspace", &workspace);
    }

    /// Tells Card `id` its Plugin's settings, `values`, when they differ from what it last heard: its
    /// Backend, if it runs, as `{"from":"settings"}`, and one that hasn't started reads them as it
    /// does. Gives them back then, for the Card's Frontend. A Card of another window hears nothing.
    pub(super) fn tell_settings(
        &self,
        window: WindowId,
        id: u64,
        values: serde_json::Value,
    ) -> Option<serde_json::Value> {
        let mut state = self.shared.state();
        let card = state.open.get_mut(&id).filter(|c| c.window == window)?;
        if card.settings.as_ref() == Some(&values) {
            return None;
        }
        card.settings = Some(values.clone());
        if let Beside::Running(backend) = &card.beside {
            backend.write("settings", Some(values.clone()));
        }
        Some(values)
    }

    /// The name of the Plugin of Card `id`, while it's open.
    pub(super) fn plugin_of(&self, id: u64) -> Option<String> {
        self.shared.state().open.get(&id).map(|c| c.plugin.clone())
    }

    /// The Cards open in `window`, in the order they opened.
    pub(super) fn in_window(&self, window: WindowId) -> Vec<u64> {
        let state = self.shared.state();
        let mut ids: Vec<u64> = state.open.iter().filter(|(_, c)| c.window == window).map(|(id, _)| *id).collect();
        ids.sort_unstable();
        ids
    }

    /// You replied to the command waiting on Card `id`, in its reply bar: the command hears the
    /// Reply and ends, and the Card stays open with no command behind it, which its Backend hears.
    pub(super) fn replied(&self, id: u64, reply: Reply) -> Result<(), PluginError> {
        let sender =
            self.shared.state().open.get_mut(&id).and_then(|c| c.waiting.take()).ok_or(PluginError::NotWaiting)?;
        // The Card is open: its command was just taken from it.
        let _ = self.to_backend(id, "waiting", &false.into());
        sender.send(PluginEvent::Replied(reply)).map_err(|_| PluginError::NotWaiting)
    }

    /// The Frontend of Card `id` called `send`: to its Backend, else to the waiting command.
    pub(super) fn frontend_sent(&self, id: u64, message: serde_json::Value) -> Result<(), PluginError> {
        if self.to_backend(id, "card", &message)? {
            return Ok(());
        }
        let state = self.shared.state();
        let sender = state.open.get(&id).and_then(|c| c.waiting.clone()).ok_or(PluginError::NotWaiting)?;
        sender.send(PluginEvent::Message(message)).map_err(|_| PluginError::NotWaiting)
    }

    /// The command line sent Card `id` `message`: to its Backend, or, without one, back to the caller
    /// to hand to the Frontend.
    /// An Action gave Card `id` its `input`: it goes to the Card's Backend, or without one is given
    /// back, for the Card's Frontend.
    pub(super) fn action(&self, id: u64, input: serde_json::Value) -> Result<Option<serde_json::Value>, PluginError> {
        Ok(match self.to_backend(id, "action", &input)? {
            true => None,
            false => Some(input),
        })
    }

    pub(super) fn command_sent(
        &self,
        id: u64,
        message: serde_json::Value,
    ) -> Result<Option<serde_json::Value>, PluginError> {
        Ok(match self.to_backend(id, "command", &message)? {
            true => None,
            false => Some(message),
        })
    }

    /// The Frontend of Card `id` called `respond`, and the Card closes. With a Backend, the response
    /// goes to it, and what it writes while it stops may still answer the command; without one, the
    /// waiting command prints it. A Backend that hasn't started yet, as the Frontend responded before
    /// it had said it loaded, starts first, with `yap` as yap's own binary.
    pub(super) fn respond(
        &self,
        id: u64,
        response: serde_json::Value,
        yap: &std::path::Path,
    ) -> Result<(), PluginError> {
        self.ready(id, yap);
        let card = self.shared.state().open.remove(&id).ok_or(PluginError::NotWaiting)?;
        match card.beside {
            Beside::Running(backend) => {
                backend.write("respond", Some(response));
                self.stop(id, card.waiting, &backend, false);
                Ok(())
            }
            _ => card
                .waiting
                .ok_or(PluginError::NotWaiting)?
                .send(PluginEvent::Response(response))
                .map_err(|_| PluginError::NotWaiting),
        }
    }

    /// Card `id` was closed: its Backend stops, and the waiting command hears so, once the Backend
    /// has had its chance to respond.
    pub(super) fn close(&self, id: u64) -> Result<(), PluginError> {
        let card = self.shared.state().open.remove(&id).ok_or(PluginError::NotWaiting)?;
        self.end(id, card, false);
        Ok(())
    }

    /// Card `id` ends without telling its command, which has gone. Gives the window it was in.
    pub(super) fn forget(&self, id: u64) -> Option<WindowId> {
        let mut card = self.shared.state().open.remove(&id)?;
        if card.waiting.take().is_some()
            && let Beside::Running(backend) = &card.beside
        {
            backend.write("waiting", Some(false.into()));
        }
        let window = card.window;
        self.end(id, card, false);
        Some(window)
    }

    fn end(&self, id: u64, card: Card, now: bool) {
        match card.beside {
            Beside::Running(backend) => self.stop(id, card.waiting, &backend, now),
            _ => {
                tell_closed(card.waiting);
            }
        }
    }

    /// Stops `backend`, keeping `waiting` until it has exited.
    fn stop(&self, id: u64, waiting: Option<Sender<PluginEvent>>, backend: &Backend, now: bool) {
        self.shared.state().ending.insert(id, Ending { waiting });
        backend.stop(now);
    }

    pub(super) fn is_waiting(&self, id: u64) -> bool {
        self.shared.state().open.get(&id).is_some_and(|c| c.waiting.is_some())
    }

    pub(super) fn window_of(&self, id: u64) -> Option<WindowId> {
        self.shared.state().open.get(&id).map(|c| c.window)
    }

    /// The Cards of Plugin `name` open in `window`.
    pub(super) fn of_plugin(&self, window: WindowId, name: &str) -> Vec<u64> {
        let state = self.shared.state();
        let mut ids: Vec<u64> =
            state.open.iter().filter(|(_, c)| c.window == window && c.plugin == name).map(|(id, _)| *id).collect();
        ids.sort_unstable();
        ids
    }

    /// yap is quitting: every Card's Backend gets SIGTERM, and every waiting command's wait ends with
    /// no ending.
    pub(super) fn quit(&self) {
        let gone: Vec<(u64, Card)> = self.shared.state().open.drain().collect();
        for (id, mut card) in gone {
            card.waiting = None;
            self.end(id, card, true);
        }
    }

    /// Window `window` is gone, with its Cards: their Backends stop, and their commands hear so, or
    /// with `quitting`, their wait ends with no ending.
    pub(super) fn window_gone(&self, window: WindowId, quitting: bool) {
        let gone: Vec<(u64, Card)> = {
            let mut state = self.shared.state();
            let ids: Vec<u64> = state.open.iter().filter(|(_, c)| c.window == window).map(|(id, _)| *id).collect();
            ids.into_iter().filter_map(|id| state.open.remove(&id).map(|card| (id, card))).collect()
        };
        for (id, mut card) in gone {
            if quitting {
                // Dropping the sender ends the command's wait with no ending.
                card.waiting = None;
            }
            self.end(id, card, quitting);
        }
    }
}

/// Card `id`'s Backend wrote `line`.
fn heard(shared: &Shared, next: &AtomicU64, id: u64, line: Line) {
    let after = {
        let mut state = shared.state();
        let State { open, ending } = &mut *state;
        let waiting = match open.get_mut(&id) {
            Some(card) => &mut card.waiting,
            None => match ending.get_mut(&id) {
                Some(ending) => &mut ending.waiting,
                None => return,
            },
        };
        match line {
            Line::Command(message) => {
                if let Some(sender) = waiting {
                    // A command that has gone has no one left to tell.
                    let _ = sender.send(PluginEvent::Message(message));
                }
                After::Nothing
            }
            Line::Respond(response) => {
                if let Some(sender) = waiting.take() {
                    // As above.
                    let _ = sender.send(PluginEvent::Response(response));
                }
                match open.remove(&id) {
                    Some(Card { window, beside: Beside::Running(backend), .. }) => {
                        ending.insert(id, Ending { waiting: None });
                        After::End(window, Some(backend))
                    }
                    Some(card) => After::End(card.window, None),
                    // It was ending already.
                    None => After::Nothing,
                }
            }
            Line::Card(message) => match open.get(&id) {
                Some(card) => After::ToFrontend(card.window, message),
                // The Card is closing: no Frontend to hear it.
                None => After::Nothing,
            },
            Line::Terminal(asked) => {
                let (run, hear_as) = match asked {
                    TerminalLine::Run(run) => (run, None),
                    TerminalLine::Heard { run, id } => (run, Some(id)),
                };
                match open.get_mut(&id) {
                    Some(card) if !run.trim().is_empty() => {
                        let hears = hear_as.map(|name| {
                            let hears = next.fetch_add(1, Ordering::Relaxed);
                            card.asked.insert(hears, name);
                            hears
                        });
                        After::Terminal(card.window, run, hears)
                    }
                    // A closing Card opens nothing: you've left it. An empty command line is no
                    // command.
                    _ => After::Nothing,
                }
            }
        }
    };
    run(shared, id, after);
}

/// The command of a Terminal that Card `card`'s Backend asked to hear of by `id` ended, or the
/// Terminal closed first: the Backend hears so, while its Card is open (ADR 0021).
fn tell_terminal(shared: &Shared, card: u64, id: &str, end: CommandEnd) {
    let backend = match shared.state().open.get(&card).map(|c| &c.beside) {
        Some(Beside::Running(backend)) => Arc::clone(backend),
        _ => return,
    };
    let message = match end {
        CommandEnd::Ended => serde_json::json!({ "id": id, "ended": true }),
        CommandEnd::Closed => serde_json::json!({ "id": id, "closed": true }),
    };
    backend.write("terminal", Some(message));
}

/// Card `id`'s Backend ended by itself, or after being stopped.
fn exited(shared: &Shared, id: u64, exit: Exit) {
    let after = {
        let mut state = shared.state();
        if let Some(ending) = state.ending.remove(&id) {
            tell_closed(ending.waiting);
            return;
        }
        match exit {
            // Exiting with 0 is the Backend's way to close its Card.
            Exit::Done => {
                let Some(card) = state.open.remove(&id) else { return };
                tell_closed(card.waiting);
                After::End(card.window, None)
            }
            Exit::Failed(why) => {
                let Some(card) = state.open.get_mut(&id) else { return };
                card.beside = Beside::Ended;
                After::Failed(card.window, why)
            }
        }
    };
    run(shared, id, after);
}

/// Tells the command waiting on a Card, if one does, that the Card closed without a response.
fn tell_closed(waiting: Option<Sender<PluginEvent>>) {
    if let Some(sender) = waiting {
        // A command that has gone has no one left to tell.
        let _ = sender.send(PluginEvent::Closed);
    }
}

/// Does what a Backend's line or exit asked of the window, once the lock is let go: the host may
/// call back into the Cards.
fn run(shared: &Shared, id: u64, after: After) {
    match after {
        After::Nothing => {}
        After::ToFrontend(window, message) => shared.host(|host| host.to_frontend(window, id, message)),
        After::End(window, backend) => {
            if let Some(backend) = backend {
                backend.stop(false);
            }
            shared.host(|host| host.end_card(window, id));
        }
        After::Failed(window, why) => shared.host(|host| host.backend_failed(window, id, why)),
        After::Terminal(window, run, hears) => shared.host(|host| host.open_terminal(window, id, run, hears)),
    }
}
