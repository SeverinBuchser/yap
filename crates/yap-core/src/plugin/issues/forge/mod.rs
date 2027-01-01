//! The Forge: where a repository's Issues are kept, and the one seam between GitHub and GitLab (ADR
//! 0022). Everything that differs between them sits behind `Forge`, with an adapter running each
//! one's CLI; the rest of the Backend names neither.

mod cli;
mod gh;
mod glab;

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use cli::{Cli, label_option};

use super::repository::remote;

/// How many Issues of a repository are asked for at once: what both CLIs give in one page.
pub(super) const LIMIT: usize = 100;

/// The account `named`, or the name GitHub and GitLab give one that's gone when there's none.
fn account(named: Option<String>) -> String {
    named.unwrap_or_else(|| "ghost".to_owned())
}

/// Why a Forge couldn't be asked.
#[derive(Debug, thiserror::Error)]
pub enum ForgeError {
    /// The Forge's CLI, of this name, isn't installed.
    #[error("{0} isn't installed")]
    Missing(String),
    /// The checkout's remote names no repository on a server.
    #[error("{} has no remote on a server", .0.display())]
    NoRemote(PathBuf),
    /// The CLI can't be run.
    #[error("can't run {cli}: {source}")]
    Run { cli: String, source: std::io::Error },
    /// The CLI failed, saying why.
    #[error("{cli} failed: {said}")]
    Failed { cli: String, said: String },
    /// The CLI's JSON isn't what it should be.
    #[error("can't read what {cli} answered: {source}")]
    Answer { cli: String, source: serde_json::Error },
}

/// What a Forge says of a host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForgeStatus {
    /// Whether the host is this Forge's: its home host, or one its CLI has an account for.
    pub claims: bool,
    /// Whether it can be asked about the host, were the host its own.
    pub access: ForgeAccess,
    /// The program it's reached with, as messages name it.
    pub cli: String,
}

/// Whether a Forge's CLI can be asked about a host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForgeAccess {
    /// The CLI isn't installed; what the Card says of that.
    Missing(String),
    /// The CLI has no account it can use for the host; what it said of that.
    SignedOut(String),
    /// The CLI has an account for the host that works.
    SignedIn,
}

/// How a Forge's CLI can be installed on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Install {
    /// This command line installs it, with the machine's package manager.
    Run(String),
    /// There's no package manager yap knows: its install page says how.
    Page(String),
}

/// A repository on a Forge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repository {
    /// The server it's on, as `github.com`.
    pub host: String,
    /// Its path there, as `owner/repo`; a GitLab's may be in nested groups.
    pub slug: String,
}

/// Which Issues of a repository to list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueFilter {
    /// Open or closed ones.
    pub state: IssueState,
    /// Only those with this label.
    pub label: Option<String>,
}

/// Whether an Issue is open or closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueState {
    Open,
    Closed,
}

impl IssueState {
    /// The state as the Card, the input and the command line name it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Closed => "closed",
        }
    }

    /// The state of that name.
    pub fn named(name: &str) -> Option<Self> {
        [Self::Open, Self::Closed].into_iter().find(|s| s.name() == name)
    }
}

/// An Issue, in the one shape the Backend knows it in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    /// Its number in its repository.
    pub number: u64,
    /// What it's titled.
    pub title: String,
    /// Whether it's open or closed.
    pub state: IssueState,
    /// The names of its labels.
    pub labels: Vec<String>,
    /// The accounts it's assigned to.
    pub assignees: Vec<String>,
    /// How many comments it has.
    pub comments: usize,
    /// Where it is on its Forge's website.
    pub url: String,
}

/// What's said in an Issue: who opened it and when, its body and its comments, oldest first, in
/// Markdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Discussion {
    /// The account that opened the Issue.
    pub author: String,
    /// When it was opened, as ISO 8601.
    pub date: String,
    /// What whoever opened it wrote, empty when nothing.
    pub body: String,
    /// The comments on it, oldest first.
    pub comments: Vec<IssueComment>,
}

/// One comment on an Issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueComment {
    /// The account that wrote it.
    pub author: String,
    /// When it was written, as ISO 8601.
    pub date: String,
    /// What it says.
    pub body: String,
}

/// One kind of Forge: everything that differs between GitHub and GitLab.
pub trait Forge {
    /// What the setting `issues.forges` calls it.
    fn key(&self) -> &'static str;

    /// Its name, as a Reference's text says it.
    fn name(&self) -> &'static str;

    /// Whether `host` is this Forge's, and whether its CLI is installed and signed in to it.
    fn status(&self, host: &str) -> Result<ForgeStatus, ForgeError>;

    /// The repository the remote of the checkout at `place` names, as git says it.
    fn repository(&self, place: &Path) -> Result<Repository, ForgeError> {
        let (host, slug) = remote(place).ok_or_else(|| ForgeError::NoRemote(place.to_path_buf()))?;
        Ok(Repository { host, slug })
    }

    /// The command line that signs its CLI in to `host`, asking as it goes: one for a Terminal.
    fn sign_in(&self, host: &str) -> String;

    /// How to install its CLI.
    fn install(&self) -> Install;

    /// The Issues of `repository` that `filter` asks for, the first 100, newest first.
    fn issues(&self, repository: &Repository, filter: &IssueFilter) -> Result<Vec<Issue>, ForgeError>;

    /// The Issue `number` of `repository`, with what's said in it.
    fn issue(&self, repository: &Repository, number: u64) -> Result<(Issue, Discussion), ForgeError>;

    /// The command line that opens Issue `number` of `repository` in the browser.
    fn browse(&self, repository: &Repository, number: u64) -> Command;
}

/// The Forges yap knows, through `gh` and `glab`, their CLIs looked for in `path` in place of `PATH`
/// when given.
pub fn cli_forges(path: Option<&OsStr>) -> Vec<Box<dyn Forge>> {
    vec![Box::new(gh::Gh(Cli::new("gh", path))), Box::new(glab::Glab(Cli::new("glab", path)))]
}
