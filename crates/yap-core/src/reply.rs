//! Replies (issue #6): an Agent shows you something with `--wait` and its command blocks until you
//! reply on that Card, with Done or with text and the references you added, or close it.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};

use serde::{Deserialize, Serialize};

/// What `yap … --wait` prints when you closed the Card without replying, after `Closed: `.
pub const CLOSED: &str = "the user closed the Card without replying";

/// Something you added to a Prompt or a Reply: lines of a file, a quote from it, or a commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reference {
    /// The file, as a path the Agent can open; or, with `commit`, the checkout it's in, unless that's
    /// the Workspace root's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The lines of `path`, as `12` or `12-18`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<String>,
    /// Text selected in `path`'s rendered view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
    /// A commit, by its hash, or `uncommitted` for the uncommitted Changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
}

/// What you send back to an Agent waiting on a Card (`GLOSSARY.md`, Reply).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Reply {
    /// Done, with nothing to say.
    Done,
    /// Text, with the references you added while it waited.
    Reply { text: String, references: Vec<Reference> },
}

impl Reply {
    /// The Reply a reply bar sends: Done without text or references, else the text, trimmed, with
    /// the references.
    pub fn new(text: Option<String>, references: Vec<Reference>) -> Self {
        let text = text.map(|t| t.trim().to_owned()).unwrap_or_default();
        if text.is_empty() && references.is_empty() { Self::Done } else { Self::Reply { text, references } }
    }
}

/// How a wait ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ending {
    /// You replied.
    Replied(Reply),
    /// You closed the Card without replying.
    Closed,
}

impl Ending {
    /// What the waiting command prints: the Reply as JSON, or `Closed: …`.
    pub fn output(&self) -> String {
        match self {
            Self::Replied(reply) => serde_json::to_string(reply).expect("a Reply serialises to JSON"),
            Self::Closed => format!("Closed: {CLOSED}"),
        }
    }
}

/// Why a Reply couldn't be sent.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum WaitError {
    /// The wait ended already, or never began.
    #[error("no Agent waits for this Reply any more")]
    NotWaiting,
}

/// The waits open now, each holding an Agent's command until it ends.
#[derive(Default)]
pub struct Waits {
    next: AtomicU64,
    open: Mutex<HashMap<u64, Sender<Ending>>>,
}

impl Waits {
    /// No waits open yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Opens a wait: its id, which names it to `reply` and `close`, and where its ending arrives.
    /// The receiver hears nothing (a disconnect) if the Waits are dropped first, as when the app
    /// quits.
    pub fn open(&self) -> (u64, Receiver<Ending>) {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (sender, receiver) = mpsc::channel();
        self.open.lock().unwrap_or_else(|e| e.into_inner()).insert(id, sender);
        (id, receiver)
    }

    /// Ends wait `id` with `reply`.
    pub fn reply(&self, id: u64, reply: Reply) -> Result<(), WaitError> {
        self.end(id, Ending::Replied(reply))
    }

    /// Ends wait `id`: you closed its Card without replying.
    pub fn close(&self, id: u64) -> Result<(), WaitError> {
        self.end(id, Ending::Closed)
    }

    /// Forgets wait `id` without ending it, once its command has gone.
    pub fn forget(&self, id: u64) {
        self.open.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
    }

    fn end(&self, id: u64, ending: Ending) -> Result<(), WaitError> {
        let sender = self.open.lock().unwrap_or_else(|e| e.into_inner()).remove(&id).ok_or(WaitError::NotWaiting)?;
        sender.send(ending).map_err(|_| WaitError::NotWaiting)
    }
}
