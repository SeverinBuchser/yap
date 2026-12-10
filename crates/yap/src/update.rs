//! Self-update in the window (ADR 0010): checking for a release at launch and daily, offering it in
//! the app menu and in a notice, installing it, and restarting into it. What decides each step is
//! in `yap_core::update`; this only wires it to Tauri.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde::Serialize;
use tauri::menu::MenuItem;
use tauri::{AppHandle, Manager, State, Wry};

use yap_core::update::{Action, Announced, Release, Releases, Status, Updater, Version, restart_warning};

use crate::app::{self, Window};
use crate::remote::Remote;
use crate::terminals::Sessions;

/// How often the app looks for a newer release once it has: daily, which stays far within GitHub's
/// 60 unauthenticated requests an hour.
const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

/// Self-update's state, and the menu item that shows it.
pub(crate) struct SelfUpdate {
    status: Mutex<Status>,
    /// `None` in a dev build, which doesn't run from an install, and when the running executable
    /// can't be found: there's nothing to replace.
    updater: Option<Updater>,
    /// `None` in a dev build, which hides it.
    item: Option<MenuItem<Wry>>,
    announced: Mutex<Announced>,
}

impl SelfUpdate {
    /// Self-update for the install the running executable belongs to, showing itself in `item`.
    /// In a dev build it does nothing: it never checks or installs.
    pub(crate) fn new(item: Option<MenuItem<Wry>>) -> Self {
        let updater = (!cfg!(debug_assertions))
            .then(|| std::env::current_exe().and_then(std::fs::canonicalize).ok())
            .flatten()
            .map(|exe| Updater::new(Releases::from_env(), exe));
        Self { status: Mutex::default(), updater, item, announced: Mutex::default() }
    }

    fn status(&self) -> MutexGuard<'_, Status> {
        self.status.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// What the page shows of self-update, in a notice at the foot of the window.
#[derive(Clone, Serialize)]
pub(crate) struct UpdateInfo {
    /// `none`, `available`, `installing`, `installed` or `failed`.
    state: &'static str,
    version: Option<String>,
    message: Option<String>,
}

impl From<&Status> for UpdateInfo {
    fn from(status: &Status) -> Self {
        let (state, version, message) = match status {
            Status::Available(release) => ("available", Some(release.version.to_string()), None),
            Status::Installing(version) => ("installing", Some(version.to_string()), None),
            Status::Installed(version) => ("installed", Some(version.to_string()), None),
            Status::Failed(message) => ("failed", None, Some(message.clone())),
            Status::Idle | Status::Checking | Status::Current => ("none", None, None),
        };
        Self { state, version, message }
    }
}

/// Starts looking for a newer release: now, and then daily, as long as the Settings allow it.
pub(crate) fn start_checking(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            // Read each time, since edits to the Settings apply at once.
            if app.state::<Window>().open.settings().check_for_updates {
                check(&app, true);
            }
            std::thread::sleep(CHECK_INTERVAL);
        }
    });
}

fn set_status(app: &AppHandle, status: Status) {
    let update = app.state::<Arc<SelfUpdate>>();
    if let Some(item) = &update.item {
        // Best effort: the menu keeps its old text.
        let _ = item.set_text(status.label());
    }
    let info = UpdateInfo::from(&status);
    *update.status() = status;
    app.state::<Arc<Remote>>().update(info);
}

/// The app menu's update item was clicked.
pub(crate) fn clicked(app: &AppHandle) {
    let action = app.state::<Arc<SelfUpdate>>().status().action();
    match action {
        Action::Check => {
            let app = app.clone();
            std::thread::spawn(move || check(&app, false));
        }
        Action::Install(release) => install(app, release),
        Action::Restart => restart(app),
        Action::Wait => {}
    }
}

/// Looks for a newer release on this thread, and moves the status along. `quietly` for the daily
/// check, which never shows an error you didn't ask for.
fn check(app: &AppHandle, quietly: bool) {
    let update = Arc::clone(&app.state::<Arc<SelfUpdate>>());
    let Some(updater) = &update.updater else { return };
    let before = update.status().clone();
    if !before.can_check() {
        return;
    }
    set_status(app, Status::Checking);
    let found = updater.newer().map_err(|e| e.to_string());
    match &found {
        Ok(Some(release)) => announce(app, &update, &release.version),
        // Best-effort: the daily check failing mustn't bother you; the log says why.
        Err(e) if quietly => eprintln!("yap: can't look for updates: {e}"),
        _ => {}
    }
    set_status(app, before.after_lookup(found, quietly));
}

/// Tells you with a system notification that `version` is there, once per version.
fn announce(app: &AppHandle, update: &SelfUpdate, version: &Version) {
    use tauri_plugin_notification::NotificationExt;
    if !update.announced.lock().unwrap_or_else(|e| e.into_inner()).first_time(version) {
        return;
    }
    let body = format!("yap {version} is available: install it from the yap menu");
    // Best effort: notifications you turned off for yap don't stop anything.
    let _ = app.notification().builder().title("yap").body(body).show();
}

/// Installs `release` on a thread of its own.
pub(crate) fn install(app: &AppHandle, release: Release) {
    let app = app.clone();
    std::thread::spawn(move || {
        let update = Arc::clone(&app.state::<Arc<SelfUpdate>>());
        let Some(updater) = &update.updater else { return };
        set_status(&app, Status::Installing(release.version.clone()));
        let result = updater.install(&release).map_err(|e| e.to_string());
        set_status(&app, Status::after_install(release.version, result));
    });
}

/// `yap update` installed `version`: the menu offers the restart.
pub(crate) fn installed(app: &AppHandle, version: Version) {
    if app.state::<Arc<SelfUpdate>>().updater.is_some() {
        set_status(app, Status::Installed(version));
    }
}

/// Restarts into the installed version: at once, or after asking when it would stop a Terminal's
/// Program or a working Agent.
pub(crate) fn restart(app: &AppHandle) {
    let app = app.clone();
    // Asking the OS what runs in each Terminal must not block the main thread.
    std::thread::spawn(move || {
        let stopping = app.state::<Arc<Sessions>>().stopping();
        match restart_warning(&stopping) {
            Some(warning) => app.state::<Arc<Remote>>().confirm_restart(warning),
            None => restart_now(&app),
        }
    });
}

/// Saves the window's state, so it comes back, and relaunches.
fn restart_now(app: &AppHandle) {
    app::save_and_close(app);
    app.restart();
}

/// The page's Install button.
#[tauri::command]
pub(crate) fn install_update(app: AppHandle, update: State<'_, Arc<SelfUpdate>>) {
    let status = update.status().clone();
    if let Action::Install(release) = status.action() {
        install(&app, release);
    }
}

/// The page's Restart button.
#[tauri::command]
pub(crate) fn restart_update(app: AppHandle) {
    restart(&app);
}

/// The page's answer to the question restarting asked: restart anyway.
#[tauri::command]
pub(crate) fn restart_anyway(app: AppHandle) {
    restart_now(&app);
}
