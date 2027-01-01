//! Which repositories a Workspace's Places belong to, as git says: the host and path each one's
//! remote names. A Worktree names the same as its main checkout, so they're one.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::place::git;

/// A repository of the Workspace with a remote on a server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Local {
    /// The server its remote is on, in lower case.
    pub(super) host: String,
    /// Its path there, as `owner/repo`.
    pub(super) slug: String,
    /// The name of the Place that stands for it.
    pub(super) name: String,
    /// The root of that Place, its main checkout when the Workspace has it.
    pub(super) root: PathBuf,
    /// The roots of every Place that belongs to it.
    roots: Vec<PathBuf>,
}

impl Local {
    /// What the Card names it by: its server and path, which stay while its Places come and go.
    pub(super) fn id(&self) -> String {
        format!("{}/{}", self.host, self.slug)
    }

    /// Whether `asked` names this repository: its `owner/repo`, or the root of one of its Places.
    pub(super) fn is(&self, asked: &str) -> bool {
        self.slug.eq_ignore_ascii_case(asked) || self.roots.iter().any(|root| root == Path::new(asked))
    }

    /// Whether the Place at `root` belongs to it.
    pub(super) fn holds(&self, root: &str) -> bool {
        self.roots.iter().any(|r| r == Path::new(root))
    }
}

/// The repositories of the Places in git of `workspace`, the `workspace` line's message, each once,
/// in the order the Workspace lists them. A Place without a remote on a server has none.
pub(super) fn of(workspace: &Value) -> Vec<Local> {
    let mut repositories: Vec<Local> = Vec::new();
    // Whether the Place standing for each is a Worktree, so its main checkout takes over.
    let mut worktrees: Vec<bool> = Vec::new();
    for place in workspace["places"].as_array().into_iter().flatten().filter(|p| p["git"] == true) {
        let Some(root) = place["root"].as_str().map(PathBuf::from) else { continue };
        let Some((host, slug)) = remote(&root) else { continue };
        let name = place["name"].as_str().unwrap_or_default().to_owned();
        let worktree = place["worktree"] == true;
        match repositories.iter().position(|r| r.host == host && r.slug.eq_ignore_ascii_case(&slug)) {
            Some(at) => {
                if worktrees[at] && !worktree {
                    (repositories[at].name, repositories[at].root) = (name, root.clone());
                    worktrees[at] = false;
                }
                repositories[at].roots.push(root);
            }
            None => {
                repositories.push(Local { host, slug, name, root: root.clone(), roots: vec![root] });
                worktrees.push(worktree);
            }
        }
    }
    repositories
}

/// The host and path of the remote of the checkout at `root`: `origin`, else the first one.
pub(super) fn remote(root: &Path) -> Option<(String, String)> {
    let line = |args: &[&str]| git(root, args).ok().map(|out| String::from_utf8_lossy(&out).into_owned());
    let remotes = line(&["remote"])?;
    let name = remotes.lines().find(|r| *r == "origin").or_else(|| remotes.lines().next())?;
    let url = line(&["remote", "get-url", name])?;
    parse(url.trim())
}

/// The host and path a remote's URL names, `None` for one on this machine.
fn parse(url: &str) -> Option<(String, String)> {
    let (authority, path) = match url.split_once("://") {
        Some(("file", _)) => return None,
        Some((_, rest)) => rest.split_once('/')?,
        // `git@host:owner/repo`, as ssh takes it: the colon comes before any slash.
        None => url.split_once(':').filter(|(host, _)| !host.contains('/'))?,
    };
    let host = authority.rsplit('@').next()?;
    let host = host.split(':').next()?.to_ascii_lowercase();
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    // The host goes on command lines: only what a server's name holds, and never an option.
    let named = host.starts_with(|c: char| c.is_ascii_alphanumeric())
        && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    (named && path.contains('/')).then(|| (host, path.to_owned()))
}
