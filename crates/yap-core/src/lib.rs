//! yap's core: everything that decides something about Sessions, Projects and plugins, free of any
//! UI dependency (ADR 0001). The `yap` crate only wires it to Tauri.

#![warn(clippy::unwrap_used)]

mod history;
mod project;
mod session;
mod watch;

pub use history::{Commit, CommitFile, MAX_COMMITS};
pub use project::{Change, Project, ProjectError, ProjectFile};
pub use session::{Program, Session, SessionError, Size};
pub use watch::{FileWatch, WatchError};

/// yap's version, as the workspace declares it.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
