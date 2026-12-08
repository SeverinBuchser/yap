//! yap's core: everything that decides something about Sessions, Workspaces and plugins, free of any
//! UI dependency (ADR 0001). The `yap` crate only wires it to Tauri.

#![warn(clippy::unwrap_used)]

mod agent;
pub mod client;
mod history;
mod place;
mod reply;
pub mod server;
mod session;
mod shell;
mod watch;
mod workspace;

pub use agent::{AgentReport, AgentState, DEFAULT_AGENT};
pub use history::{Commit, CommitFile, MAX_COMMITS};

pub use place::{Change, Place, PlaceError, PlaceFile};
pub use reply::{CLOSED, Ending, Reference, Reply, WaitError, Waits};
pub use session::{Overview, Program, ReplyWait, Running, Sent, Session, SessionError, Size};
pub use shell::{IntegrationError, ShellIntegration};
pub use watch::{FileWatch, WatchError};
pub use workspace::{Folder, Member, Places, Scope, Workspace, WorkspaceFile, reference_path};

/// yap's version, as the workspace declares it.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
