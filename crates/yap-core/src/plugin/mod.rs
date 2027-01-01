//! Plugins (issue #14, ADR 0009): what draws a Card of its own. This holds the Built-in Plugins and
//! those installed in yap's own folder (ADR 0014), the page a Plugin's Card is loaded from, and the
//! Plugins' Cards that are open, each linked to the command that opened it and to its Backend, if
//! its Plugin has one (ADR 0013). yap passes inputs, messages and responses on as JSON without
//! looking inside.

mod action;
mod backend;
mod builtin;
mod cards;
mod docker;
mod history;
mod issues;
mod package_manager;
mod page;
mod setting;
mod store;

pub use action::{Action, On as ActionOn, When as ActionWhen};
pub use builtin::Builtins;
pub use cards::PluginEvent;
pub use issues::{
    Discussion, Forge, ForgeAccess, ForgeError, ForgeStatus, Install, Issue, IssueComment, IssueFilter, IssueState,
    Repository, cli_forges,
};
pub use page::Plugin;
pub use setting::{PluginSetting, PluginSettings, SettingType, why_settings_ignored};
pub use store::{Installed, Listed};

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Receiver;

use cards::Cards;

use crate::open_workspace::OpenWorkspace;
use crate::reply::Reply;
use crate::session::Session;
use crate::windows::WindowId;
use crate::workspace::Workspace;

/// The version of the interface (ADR 0009) this yap supports: a Plugin's `plugin.json` names the one
/// it's written for.
pub const INTERFACE: u32 = 1;

/// Why a Plugin couldn't be installed, opened or heard.
#[derive(Debug, thiserror::Error)]
pub enum PluginError {
    /// A Plugin's name is its folder's name in yap's own folder, so it can't hold a path.
    #[error("{0:?} isn't a Plugin's name: use lower-case letters, digits, - and _, and not only digits")]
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
    /// You said no to installing the Plugin's Backend.
    #[error("didn't install the Plugin {0}: its Backend wasn't trusted")]
    Declined(String),
    /// No Card of that id is open.
    #[error("no Plugin's Card {0} is open")]
    NoCard(u64),
    /// No Card of that Plugin is open in the window.
    #[error("no Card of the Plugin {0} is open in this window")]
    NoCardOf(String),
    /// No Built-in Plugin of that name has a Backend: `yap backend <name>`.
    #[error("no Built-in Plugin {0} has a Backend")]
    NoBuiltinBackend(String),
    /// A Built-in Plugin's Backend can't write to its Card.
    #[error("the Backend of the Built-in Plugin {name} can't write: {source}")]
    BackendWrite { name: String, source: std::io::Error },
    /// A top-level key of the settings file or a Workspace file has that name, where the Plugin's
    /// settings would go (ADR 0020).
    #[error("a Plugin can't be named {0}: the settings or Workspace file uses that key")]
    SettingKey(String),
    /// A Built-in Plugin has that name: it can't be installed over or removed.
    #[error("{0} is a Built-in Plugin of yap's: it can't be installed over or uninstalled")]
    BuiltIn(String),
}

/// Runs the Backend of the Built-in Plugin `name` on this process's stdin and stdout, until its Card
/// closes: `yap backend <name>`, which a Built-in Plugin's `plugin.json` names (ADR 0014).
pub fn run_builtin_backend(name: &str) -> Result<(), PluginError> {
    let stdin = std::io::BufReader::new(std::io::stdin());
    match name {
        "docker" => docker::run(stdin, std::io::stdout().lock())
            .map_err(|source| PluginError::BackendWrite { name: name.to_owned(), source }),
        "history" => history::run(stdin, std::io::stdout().lock())
            .map_err(|source| PluginError::BackendWrite { name: name.to_owned(), source }),
        "issues" => issues::run(stdin, std::io::stdout().lock(), cli_forges(None))
            .map_err(|source| PluginError::BackendWrite { name: name.to_owned(), source }),
        _ => Err(PluginError::NoBuiltinBackend(name.to_owned())),
    }
}

/// Runs the Backend of the Built-in Plugin `issues` on `input` and `output` until `input` says the
/// Card closes or ends, reaching Issues through `forges`.
pub fn run_issues_backend(
    input: impl std::io::BufRead + Send + 'static,
    output: impl std::io::Write,
    forges: Vec<Box<dyn Forge>>,
) -> Result<(), PluginError> {
    issues::run(input, output, forges).map_err(|source| PluginError::BackendWrite { name: "issues".to_owned(), source })
}

/// What a Card's Backend asks of the window the Card is in. The app implements it; until it's set
/// (`Plugins::set_host`), what a Backend asks goes nowhere.
pub trait PluginHost: Send + Sync {
    /// Hands `message` to Card `id`'s Frontend, as its `receive` gets it.
    fn to_frontend(&self, window: WindowId, id: u64, message: serde_json::Value);
    /// Card `id` has ended on its Backend's side: it responded or exited with 0. The window closes it.
    fn end_card(&self, window: WindowId, id: u64);
    /// Card `id`'s Backend failed, or couldn't start. The Card stays open, showing `why`: how it
    /// ended, and the end of its stderr.
    fn backend_failed(&self, window: WindowId, id: u64, why: String);
    /// Card `id`'s Backend asked for a new Terminal in `window` running the command line `run` (ADR
    /// 0015). Card `id` is its Opener (ADR 0018). With `hears`, the Backend asked to hear when
    /// the command ends: the new Terminal runs `run` with `Plugins::run_in_terminal`, handing it
    /// `hears` (ADR 0021).
    fn open_terminal(&self, window: WindowId, id: u64, run: String, hears: Option<u64>);
}

/// Which Cards `yap plugin send` is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendTo {
    /// Every Card of the Plugin of that name, in the window the command acts on.
    Plugin(String),
    /// The Card of that id.
    Card(u64),
}

impl SendTo {
    /// What `yap plugin send` names: a Card's id when it's a number, else a Plugin's name.
    pub fn parse(target: &str) -> Self {
        target.parse().map_or_else(|_| Self::Plugin(target.to_owned()), Self::Card)
    }
}

/// The Plugins installed in a folder of yap's own, and the Cards of Plugins that are open.
pub struct Plugins {
    folder: PathBuf,
    builtins: Builtins,
    cards: Cards,
    /// yap's own binary, which a Backend run as `yap` is (ADR 0014).
    yap: PathBuf,
}

impl Plugins {
    /// The Plugins in `folder`, which needn't exist yet: each is a folder of its own name in it.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        let yap = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("yap"));
        Self { folder: folder.into(), builtins: Builtins::None, cards: Cards::default(), yap }
    }

    /// The same, running `yap` as yap's own binary for a Backend that names it.
    pub fn with_yap(self, yap: PathBuf) -> Self {
        Self { yap, ..self }
    }

    /// Sets what Cards' Backends ask of the windows. Once: later calls change nothing.
    pub fn set_host(&self, host: Arc<dyn PluginHost>) {
        self.cards.set_host(host);
    }

    /// The same, with the Built-in Plugins of `builtins`, which no installed Plugin can shadow.
    pub fn with_builtins(self, builtins: Builtins) -> Self {
        Self { builtins, ..self }
    }

    /// The settings each Plugin that can be opened declares (ADR 0020), by the Plugin's name. Not
    /// those of a Plugin whose name is a top-level key of yap's own: yap's wins.
    pub fn settings(&self) -> Vec<PluginSettings> {
        self.list()
            .into_iter()
            .filter(|listed| !listed.settings_ignored)
            .filter_map(|listed| self.load(&listed.name).ok())
            .filter(|plugin| !plugin.settings().is_empty())
            .map(|plugin| PluginSettings { plugin: plugin.name.clone(), settings: plugin.settings().to_vec() })
            .collect()
    }

    /// The names of the Plugins whose settings are left out of `settings`, because a top-level key of
    /// yap's own took their name (ADR 0020).
    pub fn ignored_settings(&self) -> Vec<String> {
        self.list().into_iter().filter(|listed| listed.settings_ignored).map(|listed| listed.name).collect()
    }

    /// The Plugins in the `plugins` folder of yap's data folder `data` (see `data_folder`).
    pub fn in_data_folder(data: &Path) -> Self {
        Self::new(data.join("plugins"))
    }

    /// Opens a Card of `plugin` in `window`, named by an id the page and the endpoint both use, to be
    /// opened with `input`. With `wait`, a command waits on it, and hears what its Plugin sends, then
    /// how the Card ended, on the receiver. Its Backend, if it has one, starts once its Frontend has
    /// loaded (`card_ready`), reading `input` first.
    pub fn open_card(
        &self,
        window: WindowId,
        wait: bool,
        plugin: &Plugin,
        input: serde_json::Value,
    ) -> (u64, Option<Receiver<PluginEvent>>) {
        self.cards.open(window, wait, plugin, input)
    }

    /// Runs `line` in the new Terminal `session` at its first prompt. `hears` is what
    /// `PluginHost::open_terminal` got: with it, the Backend that asked for the Terminal hears once
    /// when the command ends or the Terminal closes first (ADR 0021). One that no open Card asked
    /// for only runs `line`.
    pub fn run_in_terminal(&self, session: &Session, line: &str, hears: Option<u64>) {
        self.cards.run_in_terminal(session, line, hears);
    }

    /// Card `id`'s Frontend has loaded: its Backend starts. What reached it before waits until then.
    pub fn card_ready(&self, id: u64) {
        self.cards.ready(id, &self.yap);
    }

    /// An Action that reuses gave Card `id` its `input` (ADR 0017): it goes to the Card's Backend, as
    /// `{"from":"action"}`, or without one is given back, for the Card's Frontend's `open`.
    pub fn action(&self, id: u64, input: serde_json::Value) -> Result<Option<serde_json::Value>, PluginError> {
        self.cards.action(id, input)
    }

    /// The command line sent Card `id` `message` (`yap plugin open --messages`, `yap plugin send`):
    /// it goes to the Card's Backend, or without one is given back, for the Card's Frontend.
    pub fn command_message(
        &self,
        id: u64,
        message: serde_json::Value,
    ) -> Result<Option<serde_json::Value>, PluginError> {
        self.cards.command_sent(id, message)
    }

    /// The Cards `yap plugin send` reaches: every Card of a Plugin in `window`, or one Card, in
    /// whichever window it is.
    pub fn cards_for(&self, window: WindowId, to: &SendTo) -> Result<Vec<u64>, PluginError> {
        let ids = match to {
            SendTo::Card(id) => self.window_of(*id).map(|_| vec![*id]).ok_or(PluginError::NoCard(*id))?,
            SendTo::Plugin(name) => self.cards.of_plugin(window, name),
        };
        match (ids.is_empty(), to) {
            (true, SendTo::Plugin(name)) => Err(PluginError::NoCardOf(name.clone())),
            _ => Ok(ids),
        }
    }

    /// The window Card `id` is in, while it's open.
    pub fn window_of(&self, id: u64) -> Option<WindowId> {
        self.cards.window_of(id)
    }

    /// Window `window` is gone, and its Cards with it. Their Backends stop, and their commands hear
    /// that you closed them, or, with `quitting`, that yap is quitting: their wait stops with no
    /// ending, so they can tell, and Backends get SIGTERM at once.
    pub fn window_gone(&self, window: WindowId, quitting: bool) {
        self.cards.window_gone(window, quitting);
    }

    /// yap is quitting: every Card's Backend is stopped at once, and every waiting command's wait ends
    /// with no ending.
    pub fn quit(&self) {
        self.cards.quit();
    }

    /// The Frontend of Card `id` called `send(message)`: it goes to the Card's Backend, or without
    /// one to the waiting command. Fails when neither is there.
    pub fn send(&self, id: u64, message: serde_json::Value) -> Result<(), PluginError> {
        self.cards.frontend_sent(id, message)
    }

    /// The Frontend of Card `id` called `respond(response)`, and the Card closes. It goes to the
    /// Card's Backend, whose own response, if it writes one as it stops, the waiting command
    /// prints; without a Backend, the waiting command prints it.
    pub fn respond(&self, id: u64, response: serde_json::Value) -> Result<(), PluginError> {
        self.cards.respond(id, response, &self.yap)
    }

    /// Card `id` was closed without a response: its Backend stops, and the waiting command hears so.
    pub fn close(&self, id: u64) -> Result<(), PluginError> {
        self.cards.close(id)
    }

    /// Tells Card `id`'s Backend the Workspace of `window`, the Card's window, as
    /// `{"from":"workspace"}`: once before its first line from the Card, and again whenever it
    /// changed (ADR 0016). A Card without a Backend, or of another window, hears nothing.
    pub fn tell_workspace(&self, window: WindowId, id: u64, workspace: &Workspace) {
        self.cards.tell_workspace(window, id, workspace_line(workspace));
    }

    /// Tells Card `id`, of `window`, its Plugin's settings as they apply in `open`, the window's
    /// Workspace (ADR 0020), when they differ from what it last heard: its Backend reads them after
    /// its `workspace` line, and they're given back for its Frontend's `settings`. `None` for a
    /// Plugin that declares none.
    pub fn tell_settings(&self, window: WindowId, id: u64, open: &OpenWorkspace) -> Option<serde_json::Value> {
        let name = self.cards.plugin_of(id)?;
        let plugin = self.load(&name).ok()?;
        if plugin.settings().is_empty() {
            return None;
        }
        self.cards.tell_settings(window, id, open.resolve_plugin_settings(&name, plugin.settings()))
    }

    /// The same for every Card in `window`, as the settings or the Workspace file changed: the Cards
    /// whose values did, with them.
    pub fn tell_all_settings(&self, window: WindowId, open: &OpenWorkspace) -> Vec<(u64, serde_json::Value)> {
        let ids = self.cards.in_window(window);
        ids.into_iter().filter_map(|id| Some((id, self.tell_settings(window, id, open)?))).collect()
    }

    /// You replied in Card `id`'s reply bar to the command waiting on it (ADR 0016): the command
    /// prints the Reply and ends; the Card stays open. Fails when no command waits.
    pub fn replied(&self, id: u64, reply: Reply) -> Result<(), PluginError> {
        self.cards.replied(id, reply)
    }

    /// Whether a command waits on Card `id`.
    pub fn is_waiting(&self, id: u64) -> bool {
        self.cards.is_waiting(id)
    }

    /// Forgets Card `id` without telling its command, which has gone, stopping its Backend. Gives the
    /// window it was in.
    pub fn forget(&self, id: u64) -> Option<WindowId> {
        self.cards.forget(id)
    }
}

/// The Workspace as a Backend hears it: its root, and its Places, each with its root, its name, its
/// Badges, whether it's in git, and whether it's a Worktree.
fn workspace_line(workspace: &Workspace) -> serde_json::Value {
    let places = workspace.places();
    let places: Vec<serde_json::Value> = places
        .members()
        .iter()
        .map(|m| {
            serde_json::json!({
                "root": m.place.root(),
                "name": m.name,
                "badges": m.badges,
                "git": m.place.in_git(),
                "worktree": m.worktree.is_some(),
            })
        })
        .collect();
    serde_json::json!({ "root": workspace.root(), "places": places })
}
