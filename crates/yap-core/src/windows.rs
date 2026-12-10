//! The open windows, one per Workspace (ADR 0004, #20): which window a command acts on, which ones
//! come back when yap starts again, and which Workspace opens when none is open.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::open_workspace::{OpenError, OpenWorkspace};
use crate::saved::Store;

/// Names a window for as long as yap runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowId(pub u32);

impl std::fmt::Display for WindowId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A window that `Windows::open`, `restore` or `reopen` handed out.
#[derive(Clone)]
pub struct Opened {
    pub id: WindowId,
    /// Its Workspace.
    pub open: Arc<OpenWorkspace>,
    /// Whether the window is new: the app has to make it. Otherwise it was open already.
    pub created: bool,
    /// Whether the window was open without a Workspace and now has this one, as `open_replacing_empty`
    /// does: the app keeps the window and what's in it, and gives it the Workspace.
    pub replaced: bool,
}

/// The window a command acts on.
#[derive(Clone)]
pub struct Routed {
    pub id: WindowId,
    /// Its Workspace.
    pub open: Arc<OpenWorkspace>,
}

/// Why no window can take a command.
#[derive(Debug, thiserror::Error)]
pub enum RouteError {
    /// There's no window at all; a file can still be shown in one without a Workspace (#24).
    #[error("No yap window is open: open a Workspace with `yap <folder>`.")]
    NoWindow,
    /// Windows are open, but none of their Workspaces holds the path.
    #[error("{} is outside the Workspace of every open window: open it with `yap <folder>`", .0.display())]
    NoneHolds(PathBuf),
}

/// The windows that are open, the most recently used first, and what yap remembers of them.
pub struct Windows {
    settings_file: Option<PathBuf>,
    store: Store,
    state: Mutex<State>,
    /// Held while a Workspace opens (see `open`).
    opening: Mutex<()>,
}

#[derive(Default)]
struct State {
    next: u32,
    /// Most recently used first.
    windows: Vec<(WindowId, Arc<OpenWorkspace>)>,
    /// yap is quitting: its windows closing is not you closing them.
    quitting: bool,
}

impl Windows {
    /// No window yet. Workspaces open with `settings_file` for your Settings, and what's remembered
    /// of the windows is kept in `store`.
    pub fn new(settings_file: Option<PathBuf>, store: Store) -> Self {
        Self { settings_file, store, state: Mutex::default(), opening: Mutex::default() }
    }

    /// The window that has `path` (a folder or a Workspace file) open, brought to the front, else a
    /// new one.
    pub fn open(&self, path: &Path) -> Result<Opened, OpenError> {
        self.open_as(path, false)
    }

    /// As `open`, but a Workspace that isn't open yet takes the place of the window used last when
    /// that has no Workspace (#24): the same window, with its Cards, now holds the Workspace.
    pub fn open_replacing_empty(&self, path: &Path) -> Result<Opened, OpenError> {
        self.open_as(path, true)
    }

    fn open_as(&self, path: &Path, replacing_empty: bool) -> Result<Opened, OpenError> {
        // One open at a time, so two opens of one Workspace can't each find it closed and make a
        // window apiece. `state` stays free while a Workspace is read.
        let _opening = self.opening.lock().unwrap_or_else(|e| e.into_inner());
        let windows: Vec<_> = self.state().windows.clone();
        for (id, open) in windows {
            if open.is(path)? {
                self.used(id);
                return Ok(Opened { id, open, created: false, replaced: false });
            }
        }
        let open = OpenWorkspace::open(path, self.settings_file.clone())?;
        let opened = {
            let mut state = self.state();
            match state.windows.first_mut().filter(|(_, front)| replacing_empty && front.is_empty()) {
                Some((id, front)) => {
                    *front = Arc::clone(&open);
                    Opened { id: *id, open, created: false, replaced: true }
                }
                None => {
                    let id = WindowId(state.next);
                    state.next += 1;
                    state.windows.insert(0, (id, Arc::clone(&open)));
                    Opened { id, open, created: true, replaced: false }
                }
            }
        };
        self.remember();
        Ok(opened)
    }

    /// The window to show a file in when no window is open (#24): a new one without a Workspace. Its
    /// Terminals start in `home`. It isn't remembered: it doesn't come back. If a window is open by
    /// now (another command made one first), it's that one.
    pub fn open_empty(&self, home: &Path) -> Opened {
        let open = OpenWorkspace::without_folders(home, self.settings_file.clone());
        let mut state = self.state();
        if let Some((id, open)) = state.windows.first() {
            return Opened { id: *id, open: Arc::clone(open), created: false, replaced: false };
        }
        let id = WindowId(state.next);
        state.next += 1;
        state.windows.insert(0, (id, Arc::clone(&open)));
        Opened { id, open, created: true, replaced: false }
    }

    /// The windows that were open when yap quit, as it starts from the Dock or Finder, else the
    /// Workspace whose window closed last, else `home`. A Workspace that no longer opens is left
    /// out, and says why on stderr.
    pub fn restore(&self, home: Option<&Path>) -> Vec<Opened> {
        // Remembered most recent first, and opened last first so the most recent is used last.
        let remembered = self.store.windows();
        let opened: Vec<_> = remembered.iter().rev().filter_map(|path| self.open_quietly(path)).collect();
        if opened.is_empty() { self.reopen(home).into_iter().collect() } else { opened }
    }

    /// A window for what yap opens when none is open: the Workspace whose window closed last, else
    /// `home`. `None` when neither opens.
    pub fn reopen(&self, home: Option<&Path>) -> Option<Opened> {
        let last = self.store.closed_last();
        last.as_deref().into_iter().chain(home).find_map(|path| self.open_quietly(path))
    }

    fn open_quietly(&self, path: &Path) -> Option<Opened> {
        // Best effort: one that no longer opens gives way to the next.
        self.open(path).inspect_err(|e| eprintln!("yap: {e}")).ok()
    }

    /// Window `id`'s Workspace.
    pub fn get(&self, id: WindowId) -> Option<Arc<OpenWorkspace>> {
        self.state().windows.iter().find(|(w, _)| *w == id).map(|(_, open)| Arc::clone(open))
    }

    /// The window used last, if any is open.
    pub fn front(&self) -> Option<WindowId> {
        self.state().windows.first().map(|(id, _)| *id)
    }

    /// The windows that are open, the most recently used first.
    pub fn ids(&self) -> Vec<WindowId> {
        self.state().windows.iter().map(|(id, _)| *id).collect()
    }

    /// You used window `id`: it's the one used last.
    pub fn used(&self, id: WindowId) {
        {
            let mut state = self.state();
            let Some(at) = state.windows.iter().position(|(w, _)| *w == id).filter(|at| *at > 0) else { return };
            let window = state.windows.remove(at);
            state.windows.insert(0, window);
        }
        self.remember();
    }

    /// Window `id` closed. Its Workspace is the one to reopen when none is left, unless yap is
    /// quitting, when every window comes back.
    pub fn closed(&self, id: WindowId) {
        let (open, quitting) = {
            let mut state = self.state();
            let Some(at) = state.windows.iter().position(|(w, _)| *w == id) else { return };
            (state.windows.remove(at).1, state.quitting)
        };
        if quitting {
            return;
        }
        self.remember();
        if open.is_empty() {
            return;
        }
        // Best effort: it only means the Dock reopens another Workspace.
        let _ = self.store.set_closed_last(&open.identity()).inspect_err(|e| eprintln!("yap: {e}"));
    }

    /// yap is quitting: the windows closing from here on come back at the next start.
    pub fn quit(&self) {
        self.state().quitting = true;
    }

    /// Whether yap is quitting, so that a window closing isn't you closing it.
    pub fn is_quitting(&self) -> bool {
        self.state().quitting
    }

    /// A window's Workspace has another identity, as `yap save` makes it: remembers it as that.
    pub fn changed(&self) {
        self.remember();
    }

    /// The window a command acts on (#20): the window of the Terminal it runs in (`terminal`); else,
    /// with a `path`, the window used last whose Workspace holds it; else the window used last.
    /// Whether a Terminal's window holds `path` is for the command to say.
    pub fn route(&self, terminal: Option<WindowId>, path: Option<&Path>) -> Result<Routed, RouteError> {
        let windows: Vec<_> = self.state().windows.clone();
        let routed = |(id, open): &(WindowId, Arc<OpenWorkspace>)| Routed { id: *id, open: Arc::clone(open) };
        if let Some(window) = windows.iter().find(|(id, _)| Some(*id) == terminal) {
            return Ok(routed(window));
        }
        let first = windows.first().ok_or(RouteError::NoWindow)?;
        let Some(path) = path else { return Ok(routed(first)) };
        windows
            .iter()
            .find(|(_, open)| open.workspace().path_of(path).is_ok())
            .map(routed)
            .ok_or_else(|| RouteError::NoneHolds(path.to_path_buf()))
    }

    /// The window a command that shows a file acts on (#24): as `route`, but a file no window's
    /// Workspace holds goes to the window used last. With no window open it fails with
    /// `RouteError::NoWindow`: the app then makes one without a Workspace.
    pub fn route_file(&self, terminal: Option<WindowId>, path: &Path) -> Result<Routed, RouteError> {
        match self.route(terminal, Some(path)) {
            Err(RouteError::NoneHolds(_)) => self.route(None, None),
            routed => routed,
        }
    }

    /// Remembers which windows are open, most recently used first. A window without a Workspace
    /// has nothing to come back as.
    fn remember(&self) {
        let identities: Vec<_> =
            self.state().windows.iter().filter(|(_, open)| !open.is_empty()).map(|(_, open)| open.identity()).collect();
        // Best effort: without it the next start opens the Workspace closed last.
        let _ = self.store.set_windows(&identities).inspect_err(|e| eprintln!("yap: {e}"));
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}
