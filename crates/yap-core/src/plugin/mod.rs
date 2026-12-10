//! Plugins (issue #14, ADR 0009): what draws a Card of its own. This holds the Plugins installed in
//! yap's own folder, the page a Plugin's Card is loaded from, and the Plugins' Cards that are open,
//! each linked to the command that opened it. yap passes inputs, messages and responses on as JSON
//! without looking inside.

mod cards;
mod page;
mod store;

pub use cards::PluginEvent;
pub use page::Plugin;
pub use store::{Installed, Listed};

use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

use cards::Cards;

use crate::windows::WindowId;

/// The version of the interface (ADR 0009) this yap supports: a Plugin's `plugin.json` names the one
/// it's written for.
pub const INTERFACE: u32 = 1;

/// Why a Plugin couldn't be installed, opened or heard.
#[derive(Debug, thiserror::Error)]
pub enum PluginError {
    /// A Plugin's name is its folder's name in yap's own folder, so it can't hold a path.
    #[error("{0:?} isn't a Plugin's name: use lower-case letters, digits, - and _")]
    BadName(String),
    /// `plugin.json`, `index.html` or `plugin.js` is missing, or can't be read.
    #[error("can't read {path}: {source}")]
    Read { path: PathBuf, source: std::io::Error },
    /// `plugin.json` isn't what a Plugin's is.
    #[error("{path} isn't a Plugin's plugin.json: {message}")]
    Manifest { path: PathBuf, message: String },
    /// The Plugin is written for an interface this yap doesn't offer.
    #[error(
        "the Plugin {name} is written for interface {found}, and this yap offers interface {INTERFACE}: update the Plugin or yap"
    )]
    Unsupported { name: String, found: u32 },
    /// No Plugin of that name is installed.
    #[error("no Plugin {0} is installed (yap plugin list shows the ones that are)")]
    NotInstalled(String),
    /// yap's own folder can't be written.
    #[error("can't write {path}: {source}")]
    Write { path: PathBuf, source: std::io::Error },
    /// No command waits on that Plugin's Card: it closed, or nothing waits for it.
    #[error("no command waits on that Plugin's Card")]
    NotWaiting,
}

/// The Plugins installed in a folder of yap's own, and the Cards of Plugins that are open.
pub struct Plugins {
    folder: PathBuf,
    cards: Cards,
}

impl Plugins {
    /// The Plugins in `folder`, which needn't exist yet: each is a folder of its own name in it.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into(), cards: Cards::default() }
    }

    /// The Plugins in the `plugins` folder of yap's data folder `data` (see `data_folder`).
    pub fn in_data_folder(data: &Path) -> Self {
        Self::new(data.join("plugins"))
    }

    /// Opens a Card in `window`, named by an id the page and the endpoint both use. With `wait`, a
    /// command waits on it, and hears what its Plugin sends, then how the Card ended, on the receiver.
    pub fn open_card(&self, window: WindowId, wait: bool) -> (u64, Option<Receiver<PluginEvent>>) {
        self.cards.open(window, wait)
    }

    /// The window Card `id` is in, while it's open.
    pub fn window_of(&self, id: u64) -> Option<WindowId> {
        self.cards.window_of(id)
    }

    /// Window `window` is gone, and its Cards with it. Their commands hear that you closed them, or,
    /// with `quitting`, that yap is quitting: their wait stops with no ending, so they can tell.
    pub fn window_gone(&self, window: WindowId, quitting: bool) {
        self.cards.window_gone(window, quitting);
    }

    /// The Plugin of Card `id` sent the waiting command `message`.
    pub fn send(&self, id: u64, message: serde_json::Value) -> Result<(), PluginError> {
        self.cards.event(id, PluginEvent::Message(message), false)
    }

    /// The Plugin of Card `id` responded: the waiting command prints it, and the Card closes.
    pub fn respond(&self, id: u64, response: serde_json::Value) -> Result<(), PluginError> {
        self.cards.event(id, PluginEvent::Response(response), true)
    }

    /// Card `id` was closed without a response.
    pub fn close(&self, id: u64) -> Result<(), PluginError> {
        self.cards.event(id, PluginEvent::Closed, true)
    }

    /// Whether a command waits on Card `id`.
    pub fn is_waiting(&self, id: u64) -> bool {
        self.cards.is_waiting(id)
    }

    /// Forgets Card `id` without telling its command, which has gone. Gives the window it was in.
    pub fn forget(&self, id: u64) -> Option<WindowId> {
        self.cards.forget(id)
    }
}
