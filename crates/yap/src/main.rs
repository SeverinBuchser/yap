//! yap: a terminal for running Claude Code, with plugins. One binary, two roles (ADR 0005): with no
//! arguments it is the app, as Finder and the Dock start it (a desktop launcher on Linux passes
//! `--last`); with arguments it is the CLI Agents
//! drive the app with. This crate is a thin Tauri shell around `yap-core` (ADR 0001).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![warn(clippy::unwrap_used)]

mod app;
mod cli;
mod files;
mod menu;
mod remote;
mod settings;
mod terminals;
mod update;
mod windows;

use std::path::PathBuf;

/// How a desktop launcher starts the app, as the Dock does on macOS: with the Workspace open last,
/// wherever it runs. `packaging/linux/yap.desktop` passes it.
const LAST_FLAG: &str = "--last";

/// How the CLI starts the app with a Workspace: `yap --workspace <folder or Workspace file>`.
const WORKSPACE_FLAG: &str = "--workspace";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [] => start(None, false),
        [flag] if flag == LAST_FLAG => start(None, true),
        [flag, path] if flag == WORKSPACE_FLAG => start(Some(PathBuf::from(path)), false),
        // Older macOS adds a process serial number when Finder starts an app.
        [psn] if psn.starts_with("-psn_") => start(None, false),
        _ => std::process::exit(cli::run(&args)),
    }
}

/// Starts the app, unless one runs already: then that one is asked for the same (a second yap would
/// restore the same windows and only fail to take the port). With no `path`, the folder yap was
/// started from is opened, unless `last` says a launcher started it.
fn start(path: Option<PathBuf>, last: bool) {
    let folder = path.or_else(|| app::launch_folder(last));
    if let Some(code) = cli::hand_over(folder.as_deref()) {
        std::process::exit(code);
    }
    app::run(folder);
}
