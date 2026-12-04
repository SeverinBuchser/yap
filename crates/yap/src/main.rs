//! yap: a terminal for running Claude Code, with plugins. This crate is a thin Tauri shell around
//! `yap-core` (ADR 0001).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![warn(clippy::unwrap_used)]

mod app;

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("yap {}", yap_core::VERSION);
        return;
    }
    app::run();
}
