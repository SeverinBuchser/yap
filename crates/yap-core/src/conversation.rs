//! Conversations, and how Agents resume them (ADR 0008): an adapter per Agent says which
//! Conversation a process has and which command resumes it. Everything else knows no particular
//! Agent.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// Where `claude` is usually installed, for a yap opened from Finder, which has almost no `PATH`.
/// `~/` is your home folder.
const USUAL_FOLDERS: &[&str] = &["~/.local/bin", "~/.claude/local", "/opt/homebrew/bin", "/usr/local/bin"];

/// A Conversation an Agent can resume.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conversation {
    /// The Agent, by the name of its command.
    pub agent: String,
    /// What the Agent calls the Conversation.
    pub id: String,
}

impl Conversation {
    /// The words of the command that resumes it, or `None` when yap has no adapter for its Agent.
    pub(crate) fn resume_command(&self) -> Option<Vec<&str>> {
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        // It ends up on a command line: an ID that could be an option isn't one.
        if !self.id.chars().all(plain) || self.id.starts_with('-') || self.id.is_empty() {
            return None;
        }
        adapter(&self.agent).map(|adapter| (adapter.resume)(&self.id))
    }
}

/// Environment variables, each a name and its value.
type Environment = [(String, String)];

/// How yap resumes one Agent's Conversations.
struct Adapter {
    agent: &'static str,
    /// The ID of the Conversation the process group `leader` has, if the Agent knows. `env` is the
    /// environment its Terminal set.
    find: fn(leader: u32, env: &Environment) -> Option<String>,
    /// The words of the command that resumes the Conversation `id`.
    resume: for<'a> fn(id: &'a str) -> Vec<&'a str>,
}

const ADAPTERS: &[Adapter] =
    &[Adapter { agent: "claude", find: claude_conversation, resume: |id| vec!["claude", "--resume", id] }];

fn adapter(agent: &str) -> Option<&'static Adapter> {
    ADAPTERS.iter().find(|adapter| adapter.agent == agent)
}

/// Whether yap can resume `agent`'s Conversations.
pub(crate) fn resumes(agent: &str) -> bool {
    adapter(agent).is_some()
}

/// The Conversation `agent`, running as the process group `leader`, has right now.
pub(crate) fn find(agent: &str, leader: u32, env: &Environment) -> Option<Conversation> {
    let id = (adapter(agent)?.find)(leader, env)?;
    Some(Conversation { agent: agent.to_owned(), id })
}

/// One running Claude Code, as `claude agents --json` lists it.
#[derive(Deserialize)]
struct ClaudeProcess {
    pid: Option<u32>,
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
}

fn claude_conversation(leader: u32, env: &Environment) -> Option<String> {
    let output = Command::new(claude_command(env)?)
        .args(["agents", "--json"])
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let listed: Vec<ClaudeProcess> = serde_json::from_slice(&output.stdout).ok()?;
    let is_leader = |process: &&ClaudeProcess| process.pid == Some(leader);
    // Started by a script, it's another process of the same group.
    let in_group = |process: &&ClaudeProcess| process.pid.is_some_and(|pid| group_of(pid) == Some(leader));
    listed.iter().find(is_leader).or_else(|| listed.iter().find(in_group))?.session_id.clone()
}

/// Where the `claude` command is: on the `PATH` in `env` or yap's own, where it's usually
/// installed, or wherever your shell finds it.
fn claude_command(env: &Environment) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let usual = USUAL_FOLDERS.iter().map(|f| f.strip_prefix("~/").map_or_else(|| PathBuf::from(f), |f| home.join(f)));
    let set = env.iter().rev().find(|(k, _)| k == "PATH").map(|(_, v)| v.into());
    let path = set.or_else(|| std::env::var_os("PATH")).unwrap_or_default();
    let found = std::env::split_paths(&path).chain(usual).map(|dir| dir.join("claude")).find(|file| file.is_file());
    // Asked once: an interactive shell takes a moment to start.
    static FROM_SHELL: OnceLock<Option<PathBuf>> = OnceLock::new();
    found.or_else(|| FROM_SHELL.get_or_init(claude_from_shell).clone())
}

fn claude_from_shell() -> Option<PathBuf> {
    let shell = std::env::var_os("SHELL")?;
    let output = Command::new(shell)
        .args(["-lic", "command -v claude"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let printed = String::from_utf8_lossy(&output.stdout).into_owned();
    printed.lines().map(str::trim).find(|line| line.starts_with('/') && Path::new(line).is_file()).map(PathBuf::from)
}

/// The process group of process `pid`.
fn group_of(pid: u32) -> Option<u32> {
    let output = Command::new("/bin/ps").args(["-o", "pgid=", "-p", &pid.to_string()]).output().ok()?;
    String::from_utf8_lossy(&output.stdout).trim().parse().ok()
}
