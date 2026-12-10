//! Self-update in the window (ADR 0010): checking for a release at launch and daily, offering it in
//! the app menu and in a notice, installing it, and restarting into it. What decides each step is
//! in `yap_core::update`; this only wires it to Tauri.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::menu::MenuItem;
use tauri::{AppHandle, Manager, Wry};

use yap_core::update::{Action, Announced, Releases, SharedStatus, Status, Updater, Version, restart_warning};
use yap_core::{checks_for_updates, settings_file};

use crate::app;
use crate::remote::Remote;
use crate::terminals::Sessions;

/// How often the app looks for a newer release once it has: daily, which stays far within GitHub's
/// 60 unauthenticated requests an hour.
const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

/// Self-update's state, and the menu item that shows it.
pub(crate) struct SelfUpdate {
    /// Moved along only through its own transitions, which each decide under one lock.
    status: SharedStatus,
    /// `None` in a dev build, which doesn't run from an install, and when the running executable
    /// can't be found: there's nothing to replace.
    updater: Option<Updater>,
    /// `None` in a dev build, which hides it.
    item: Option<MenuItem<Wry>>,
    announced: Mutex<Announced>,
}

impl SelfUpdate {
    /// Self-update for the install the running executable belongs to, showing itself in `item`, and
    /// remembering what it announced in `data`, yap's data folder. In a dev build it does nothing:
    /// it never checks or installs.
    pub(crate) fn new(item: Option<MenuItem<Wry>>, data: &Path) -> Self {
        let updater = (!cfg!(debug_assertions))
            .then(|| std::env::current_exe().and_then(std::fs::canonicalize).ok())
            .flatten()
            .map(|exe| Updater::new(Releases::from_env(), exe));
        let announced = Announced::stored_in(data);
        Self { status: SharedStatus::default(), updater, item, announced: Mutex::new(announced) }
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
            // Read each time, since edits to the Settings apply at once. It's your settings file
            // itself, not a window's Settings: with no window open (macOS after the last one
            // closes) `checkForUpdates: false` still holds.
            let file = settings_file(cfg!(debug_assertions), |key| std::env::var(key).ok());
            if checks_for_updates(file.as_deref()) {
                check(&app, true);
            }
            std::thread::sleep(CHECK_INTERVAL);
        }
    });
}

/// Shows the status as it is now, in the menu item and on every page. Read at the moment of showing, so
/// two moves that race can't leave the menu on the older one.
fn publish(app: &AppHandle) {
    let update = app.state::<Arc<SelfUpdate>>();
    let status = update.status.get();
    if let Some(item) = &update.item {
        // Best effort: the menu keeps its old text.
        let _ = item.set_text(status.label()).inspect_err(|e| eprintln!("yap: can't update the menu item: {e}"));
    }
    app.state::<Arc<Remote>>().update(UpdateInfo::from(&status));
}

/// The app menu's update item was clicked.
pub(crate) fn clicked(app: &AppHandle) {
    let action = app.state::<Arc<SelfUpdate>>().status.get().action();
    match action {
        Action::Check => {
            let app = app.clone();
            std::thread::spawn(move || check(&app, false));
        }
        Action::Install(_) => install(app),
        Action::Restart => restart(app),
        Action::Wait => {}
    }
}

/// Looks for a newer release on this thread, and moves the status along. `quietly` for the daily
/// check, which never shows an error you didn't ask for.
fn check(app: &AppHandle, quietly: bool) {
    let update = Arc::clone(&app.state::<Arc<SelfUpdate>>());
    let Some(updater) = &update.updater else { return };
    let Some(before) = update.status.begin_check() else { return };
    publish(app);
    let found = updater.newer().map_err(|e| e.to_string());
    match &found {
        Ok(Some(release)) => announce(app, &update, &release.version),
        // Best-effort: the daily check failing mustn't bother you; the log says why.
        Err(e) if quietly => eprintln!("yap: can't look for updates: {e}"),
        _ => {}
    }
    if update.status.end_check(before, found, quietly) {
        publish(app);
    }
}

/// Tells you with a system notification that `version` is there, once per version.
fn announce(app: &AppHandle, update: &SelfUpdate, version: &Version) {
    use tauri_plugin_notification::NotificationExt;
    if !update.announced.lock().unwrap_or_else(|e| e.into_inner()).first_time(version) {
        return;
    }
    let body = format!("yap {version} is available: install it from the yap menu");
    // Best effort: notifications you turned off for yap don't stop anything.
    let _ = app
        .notification()
        .builder()
        .title("yap")
        .body(body)
        .show()
        .inspect_err(|e| eprintln!("yap: can't notify: {e}"));
}

/// Installs the release on offer on a thread of its own, unless one is installing already or none is
/// on offer: the status moves to `Installing` before the thread starts, so a second click does nothing.
pub(crate) fn install(app: &AppHandle) {
    let update = Arc::clone(&app.state::<Arc<SelfUpdate>>());
    if update.updater.is_none() {
        return;
    }
    let Some(release) = update.status.begin_install() else { return };
    publish(app);
    let app = app.clone();
    std::thread::spawn(move || {
        let Some(updater) = &update.updater else { return };
        let result = updater.install(&release).map_err(|e| e.to_string());
        update.status.end_install(release.version, result);
        publish(&app);
    });
}

/// `yap update` installed `version`: the menu offers the restart.
pub(crate) fn installed(app: &AppHandle, version: Version) {
    let update = app.state::<Arc<SelfUpdate>>();
    if update.updater.is_some() {
        update.status.installed(version);
        publish(app);
    }
}

/// Restarts into the installed version: at once, or after asking when it would stop a Terminal's
/// Program or a working Agent.
pub(crate) fn restart(app: &AppHandle) {
    if !app.state::<Arc<SelfUpdate>>().status.restart_allowed() {
        return;
    }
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

/// Saves the windows' state, so every window comes back, and relaunches.
fn restart_now(app: &AppHandle) {
    app::save_and_close_all(app);
    #[cfg(target_os = "macos")]
    if relaunch_once_gone() {
        app.exit(0);
        return;
    }
    app.restart();
}

/// macOS: has LaunchServices open the bundle once this process has exited, as Sparkle does, and
/// says whether that's arranged. Tauri's restart runs `open -n` while this process still runs:
/// `-n` makes the new one a second instance with a Dock icon of its own, and the icon pinned to the
/// Dock stays with the instance that quit, and no longer opens yap.
#[cfg(target_os = "macos")]
fn relaunch_once_gone() -> bool {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};

    let Some(bundle) = std::env::current_exe().and_then(std::fs::canonicalize).ok().and_then(|exe| {
        let bundle = exe.parent()?.parent()?.parent()?.to_owned();
        bundle.extension().is_some_and(|ext| ext == "app").then_some(bundle)
    }) else {
        return false;
    };
    // `$1` is this process, `$2` the bundle. A process group of its own, so it outlives this one.
    let script = r#"while kill -0 "$1" 2>/dev/null; do sleep 0.1; done; exec /usr/bin/open "$2""#;
    Command::new("/bin/sh")
        .args(["-c", script, "yap-relaunch"])
        .arg(std::process::id().to_string())
        .arg(bundle)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .is_ok()
}

/// The page's Install button. What it installs is the release on offer, whatever the page says.
#[tauri::command]
pub(crate) fn install_update(app: AppHandle) {
    install(&app);
}

/// The page's Restart button; nothing happens unless an update is installed.
#[tauri::command]
pub(crate) fn restart_update(app: AppHandle) {
    restart(&app);
}

/// The page's answer to the question restarting asked: restart anyway, which is only for an update
/// that is installed.
#[tauri::command]
pub(crate) fn restart_anyway(app: AppHandle) {
    if app.state::<Arc<SelfUpdate>>().status.restart_allowed() {
        restart_now(&app);
    }
}
