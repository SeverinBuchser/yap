//! yap's core: everything that decides something about Sessions and plugins, free of any UI
//! dependency (ADR 0001). The `yap` crate only wires it to Tauri.

#![warn(clippy::unwrap_used)]

mod session;

pub use session::{Program, Session, SessionError, Size};

/// yap's version, as the workspace declares it.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
