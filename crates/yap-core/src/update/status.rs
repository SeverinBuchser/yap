//! Where the app's self-update stands, which its app menu shows as one item and the window shows
//! as a notice.

use std::sync::{Mutex, MutexGuard};

use super::{Release, Version};

/// Where the app's self-update stands. The app moves it along; the menu shows [`Status::label`]
/// and clicking the item does what [`Status::action`] says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Status {
    /// Nothing looked up yet, or the lookup found nothing newer.
    #[default]
    Idle,
    /// Looking for a newer release.
    Checking,
    /// The running version is the newest one this install is offered.
    Current,
    /// This release is offered.
    Available(Release),
    /// This release is being downloaded and installed.
    Installing(Version),
    /// This version replaced the install; a restart runs it.
    Installed(Version),
    /// The last lookup or install failed, with the reason.
    Failed(String),
}

/// What clicking the update item does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Look for a newer release.
    Check,
    /// Install this release.
    Install(Release),
    /// Relaunch into the installed version, after asking when that would stop something.
    Restart,
    /// Nothing while work is under way.
    Wait,
}

impl Status {
    /// The menu item's text.
    pub fn label(&self) -> String {
        match self {
            Status::Idle => "Check for Updates…".to_owned(),
            Status::Checking => "Checking for Updates…".to_owned(),
            Status::Current => "yap is up to date".to_owned(),
            Status::Available(release) => format!("Install yap {}", release.version),
            Status::Installing(version) => format!("Installing yap {version}…"),
            Status::Installed(version) => format!("Restart to Run yap {version}"),
            Status::Failed(_) => "Update Failed: Try Again".to_owned(),
        }
    }

    /// What clicking the item does now.
    pub fn action(&self) -> Action {
        match self {
            Status::Idle | Status::Current | Status::Failed(_) => Action::Check,
            Status::Available(release) => Action::Install(release.clone()),
            Status::Installed(_) => Action::Restart,
            Status::Checking | Status::Installing(_) => Action::Wait,
        }
    }

    /// Whether a lookup may start now: not while one runs, nor while an update is installing or
    /// waits for its restart.
    pub fn can_check(&self) -> bool {
        !matches!(self, Status::Checking | Status::Installing(_) | Status::Installed(_))
    }

    /// The status after a lookup that started at `self` returned `found` (the release offered,
    /// or the error's message). A lookup you didn't ask for (`quietly`, the daily check) that
    /// finds nothing or fails leaves the item as it was, so it never shows an error unasked.
    pub fn after_lookup(self, found: Result<Option<Release>, String>, quietly: bool) -> Status {
        match found {
            Ok(Some(release)) => Status::Available(release),
            Ok(None) | Err(_) if quietly => self,
            Ok(None) => Status::Current,
            Err(message) => Status::Failed(message),
        }
    }

    /// The status after installing `version` ended with `result` (the error's message on failure).
    pub fn after_install(version: Version, result: Result<(), String>) -> Status {
        match result {
            Ok(()) => Status::Installed(version),
            Err(message) => Status::Failed(message),
        }
    }
}

/// The [`Status`] the app's threads share: the daily check, a click on the menu item, the page's
/// buttons and `yap update` all move it along. Each move is decided under one lock, so two of them
/// can't both start an install, and a lookup can't write over an install that finished meanwhile.
#[derive(Debug, Default)]
pub struct SharedStatus(Mutex<Status>);

impl SharedStatus {
    fn lock(&self) -> MutexGuard<'_, Status> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Where self-update stands now.
    pub fn get(&self) -> Status {
        self.lock().clone()
    }

    /// Starts a lookup if [`Status::can_check`] allows one, and returns the status to hand back to
    /// [`SharedStatus::end_check`]; `None` when one runs or an update is installing or installed.
    pub fn begin_check(&self) -> Option<Status> {
        let mut status = self.lock();
        status.can_check().then(|| std::mem::replace(&mut *status, Status::Checking))
    }

    /// Ends the lookup that began at `before` with `found` (see [`Status::after_lookup`]). Returns
    /// whether the status changed: it doesn't when something else moved it since the lookup began,
    /// as `yap update` installing does.
    pub fn end_check(&self, before: Status, found: Result<Option<Release>, String>, quietly: bool) -> bool {
        let mut status = self.lock();
        if *status != Status::Checking {
            return false;
        }
        *status = before.after_lookup(found, quietly);
        true
    }

    /// Starts installing the release on offer, if one is: the status becomes `Installing`, and the
    /// release is returned. `None` when none is on offer or an install already runs, so a second
    /// click doesn't start a second install.
    pub fn begin_install(&self) -> Option<Release> {
        let mut status = self.lock();
        let Status::Available(release) = &*status else { return None };
        let release = release.clone();
        *status = Status::Installing(release.version.clone());
        Some(release)
    }

    /// Ends the install of `version` with `result` (see [`Status::after_install`]).
    pub fn end_install(&self, version: Version, result: Result<(), String>) {
        *self.lock() = Status::after_install(version, result);
    }

    /// `yap update` installed `version`: a restart runs it.
    pub fn installed(&self, version: Version) {
        *self.lock() = Status::Installed(version);
    }

    /// Whether a restart may run now: only once an update is installed. The page asks for it with
    /// buttons, but the core decides.
    pub fn restart_allowed(&self) -> bool {
        matches!(*self.lock(), Status::Installed(_))
    }
}
