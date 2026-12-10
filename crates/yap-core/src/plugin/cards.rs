//! The Plugins' Cards that are open: each is in a window, and may link its Plugin to the command that
//! waits on it.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};

use super::PluginError;
use crate::windows::WindowId;

/// What reaches the command waiting on a Plugin's Card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginEvent {
    /// The Plugin called `send`.
    Message(serde_json::Value),
    /// The Plugin called `respond`: the end.
    Response(serde_json::Value),
    /// You closed the Card without a response: the end.
    Closed,
}

#[derive(Default)]
struct State {
    /// The window each open Card is in.
    windows: HashMap<u64, WindowId>,
    /// The command waiting on a Card, if one does.
    waiting: HashMap<u64, Sender<PluginEvent>>,
}

#[derive(Default)]
pub(super) struct Cards {
    next: AtomicU64,
    state: Mutex<State>,
}

impl Cards {
    pub(super) fn open(&self, window: WindowId, wait: bool) -> (u64, Option<Receiver<PluginEvent>>) {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let mut state = self.state();
        state.windows.insert(id, window);
        if !wait {
            return (id, None);
        }
        let (sender, receiver) = mpsc::channel();
        state.waiting.insert(id, sender);
        (id, Some(receiver))
    }

    /// Hands `event` to the command waiting on Card `id`; `end` events also end the Card.
    pub(super) fn event(&self, id: u64, event: PluginEvent, end: bool) -> Result<(), PluginError> {
        let mut state = self.state();
        let sender = if end {
            state.windows.remove(&id);
            state.waiting.remove(&id)
        } else {
            state.waiting.get(&id).cloned()
        };
        sender.ok_or(PluginError::NotWaiting)?.send(event).map_err(|_| PluginError::NotWaiting)
    }

    pub(super) fn is_waiting(&self, id: u64) -> bool {
        self.state().waiting.contains_key(&id)
    }

    pub(super) fn window_of(&self, id: u64) -> Option<WindowId> {
        self.state().windows.get(&id).copied()
    }

    /// Card `id` ends without telling its command, which has gone. Gives the window it was in.
    pub(super) fn forget(&self, id: u64) -> Option<WindowId> {
        let mut state = self.state();
        state.waiting.remove(&id);
        state.windows.remove(&id)
    }

    pub(super) fn window_gone(&self, window: WindowId, quitting: bool) {
        let ended: Vec<Sender<PluginEvent>> = {
            let mut state = self.state();
            let ids: Vec<u64> = state.windows.iter().filter(|(_, w)| **w == window).map(|(id, _)| *id).collect();
            for id in &ids {
                state.windows.remove(id);
            }
            ids.iter().filter_map(|id| state.waiting.remove(id)).collect()
        };
        if quitting {
            // Dropping the senders ends each command's wait with no ending.
            return;
        }
        for sender in ended {
            // A command that has gone has no one left to tell.
            let _ = sender.send(PluginEvent::Closed);
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}
