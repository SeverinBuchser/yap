//! yap's core: everything that decides something about Sessions, Workspaces and plugins, free of any
//! UI dependency (ADR 0001). The `yap` crate only wires it to Tauri.

#![warn(clippy::unwrap_used)]

mod agent;
pub mod client;
mod clipboard;
mod conversation;
mod dotenv;
mod editor;
mod find;
mod fonts;
mod history;
mod jsonc;
mod open_workspace;
mod outside;
mod place;
mod plugin;
mod problem_log;
mod reply;
mod saved;
pub mod server;
mod session;
mod settings;
mod settings_edit;
mod shell;
mod theme;
pub mod update;
mod watch;
mod web;
mod windows;
mod workspace;
mod workspace_file;

pub use agent::{AgentReport, AgentState};
pub use clipboard::copied_text;
pub use conversation::Conversation;
pub use editor::text_editor_commands;
pub use find::{FindError, FindQuery, Found, FoundFile, FoundMatch, MAX_MATCHES};
pub use fonts::installed_fonts;
pub use history::{Commit, CommitFile, MAX_COMMITS};
pub use open_workspace::{OpenError, OpenWorkspace};
pub use outside::{OutsideError, check_outside, read_outside};
pub use place::{Change, Place, PlaceError, PlaceFile};
pub use plugin::{
    Action, ActionOn, ActionWhen, Builtins, Discussion, Forge, ForgeAccess, ForgeError, ForgeStatus, INTERFACE,
    Install, Installed, Issue, IssueComment, IssueFilter, IssueState, Listed, Plugin, PluginError, PluginEvent,
    PluginHost, PluginSetting, PluginSettings, Plugins, Repository, SendTo, SettingType, cli_forges,
    run_builtin_backend, run_issues_backend, why_settings_ignored,
};
pub use problem_log::ProblemLog;
pub use reply::{CLOSED, Ending, Reference, Reply, WaitError, Waits};
pub use saved::{Card, FileName, Frame, Node, RestorePoint, Saved, SavedError, Saver, Store, data_folder};
pub use session::{Overview, Program, Reloaded, ReplyWait, Running, Sent, Session, SessionError, Size};
pub use settings::{Settings, checks_for_updates, create_settings, settings_file, step_zoom};
pub use settings_edit::{ScopeView, SettingInfo, SettingState, SettingsError, SettingsScope, SettingsView};
pub use shell::{IntegrationError, ShellIntegration};
pub use theme::{Appearance, COLORS, DEFAULT_THEME, Mode, Theme, ThemeSetting, builtin_themes, themes_folder};
pub use watch::{FileWatch, WatchError};
pub use web::{WebLinkError, browser_command};
pub use windows::{Opened, RouteError, Routed, WindowId, Windows};
pub use workspace::{FileAt, Folder, ListedFile, Member, Places, Scope, Workspace, reference_path};
pub use workspace_file::{WorkspaceFileError, is_workspace_file};

/// yap's version, as the workspace declares it.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
