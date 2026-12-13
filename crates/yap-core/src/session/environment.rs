//! Reloading the Workspace's environment in a Terminal (ADR 0019). yap writes the variables to the
//! Session's env file as a script for its shell, with a count, and presses the reload key when the
//! shell waits at its prompt. The shell integration loads the script there, or at its next prompt,
//! and answers with the count it loaded. Nothing is typed, so nothing lands in the shell's history.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

use super::{PLUGIN_DIRS, Session, SessionError};
use crate::shell::RELOAD_KEY;

/// How long yap waits for a shell at its prompt to load the environment after the reload key: it
/// loads at once unless it's busy drawing its prompt.
const SHELL_LOADS: Duration = Duration::from_secs(3);

/// How a Session took a reload of the Workspace's environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reloaded {
    /// Its shell loaded the variables.
    Loaded,
    /// Its shell isn't at its prompt, because `name` runs: it loads them at its next prompt.
    Waits { name: String },
    /// `name` runs without shell integration, so nothing can reach it.
    Unreachable { name: String },
}

/// What a Session knows of the environments its shell loaded.
#[derive(Debug, Default)]
pub(super) struct Loads {
    /// The count of the last environment written, 0 before any.
    written: u64,
    /// The count the shell last said it loaded.
    loaded: u64,
    /// The names yap set in the shell, as of the environment it last loaded.
    names: BTreeSet<String>,
    /// The names each environment written since sets, by its count.
    pending: Vec<(u64, BTreeSet<String>)>,
}

impl Loads {
    /// The Session's start: its Program was given `names`.
    pub(super) fn started_with(names: BTreeSet<String>) -> Self {
        Self { names, ..Self::default() }
    }

    /// Whether an environment was written that the shell hasn't loaded yet.
    pub(super) fn waits(&self) -> bool {
        self.loaded < self.written
    }

    /// The shell said it loaded environment `count`.
    pub(super) fn loaded(&mut self, count: u64) {
        if count <= self.loaded {
            return;
        }
        self.loaded = count;
        if let Some((_, names)) = self.pending.iter().find(|(written, _)| *written == count) {
            self.names = names.clone();
        }
        self.pending.retain(|(written, _)| *written > count);
    }

    /// Counts a new environment setting `names`, and says which names it unsets: those yap set
    /// that it doesn't. They include those of any environment written that the shell may have
    /// loaded meanwhile, so none is left behind; a name yap never set is never among them.
    fn write(&mut self, names: BTreeSet<String>) -> (u64, Vec<String>) {
        let set = self.pending.iter().flat_map(|(_, n)| n).chain(&self.names);
        let gone = set.filter(|name| !names.contains(*name)).cloned().collect::<BTreeSet<_>>();
        self.written += 1;
        self.pending.push((self.written, names));
        (self.written, gone.into_iter().collect())
    }
}

impl Session {
    /// Hands the shell the Workspace's environment, `variables`, read again (ADR 0019): it sets
    /// them, the Claude Code plugin folders as a new Terminal gets them, and unsets those yap set
    /// before that are gone. A shell at its prompt loads them at once, this waiting for it; one
    /// that runs a Program loads them at its next prompt. A reload that still waits is replaced,
    /// not queued behind.
    pub fn reload_environment(&self, variables: &[(String, String)]) -> Result<Reloaded, SessionError> {
        let shared = &self.shared;
        let Some(integrated) = &shared.integrated else {
            return Ok(Reloaded::Unreachable { name: self.foreground_name().unwrap_or_else(|| shared.name.clone()) });
        };
        let variables = with_claude_plugin(variables, shared.claude_plugin.as_deref());
        let (count, at_prompt) = {
            let mut state = shared.state();
            let (count, gone) = state.environment.write(variables.keys().cloned().collect());
            let script = integrated.shell.environment_script(count, &variables.into_iter().collect::<Vec<_>>(), &gone);
            write_atomically(&integrated.env_file, &script).map_err(|e| SessionError::EnvFile(e.to_string()))?;
            (count, state.marks && state.at_prompt)
        };
        shared.changed();
        if at_prompt {
            shared.write(RELOAD_KEY)?;
            let state = shared.state();
            let loaded = |s: &super::State| s.environment.loaded >= count || s.ended;
            drop(
                shared
                    .changed
                    .wait_timeout_while(state, SHELL_LOADS, |s| !loaded(s))
                    .unwrap_or_else(|e| e.into_inner()),
            );
        }
        if shared.state().environment.loaded >= count {
            return Ok(Reloaded::Loaded);
        }
        let name = self.running().map(|r| r.name().to_owned()).unwrap_or_else(|| shared.name.clone());
        Ok(Reloaded::Waits { name })
    }
}

/// `variables`, the later of two with the same name winning, with yap's Claude Code plugin in
/// `plugin` after the plugin folders they or yap's own environment set, as a new Terminal has it.
fn with_claude_plugin(variables: &[(String, String)], plugin: Option<&Path>) -> BTreeMap<String, String> {
    let mut variables: BTreeMap<String, String> = variables.iter().cloned().collect();
    if let Some(plugin) = plugin {
        let yours = variables.get(PLUGIN_DIRS).cloned().or_else(|| std::env::var(PLUGIN_DIRS).ok());
        variables.insert(PLUGIN_DIRS.to_owned(), super::plugin_dirs(yours, plugin));
    }
    variables
}

/// Writes `text` to `file`, readable only by you, in one step: a shell reading it meanwhile sees
/// either the old script or the new, never half of one.
fn write_atomically(file: &Path, text: &str) -> std::io::Result<()> {
    let mut next = file.as_os_str().to_owned();
    next.push(".next");
    super::prompt::write_private(Path::new(&next), text)?;
    std::fs::rename(&next, file)
}
