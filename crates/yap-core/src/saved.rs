//! What yap keeps of a Workspace between launches (#11): its Layout, with what each Card shows and
//! each Terminal's folder and Conversation, and the window's place on screen. It's in yap's own
//! folder, one entry per Workspace file, or per folder when there's none.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::conversation::Conversation;

/// How much of a window's top must be on a screen for you to be able to drag it, in points.
const GRABBABLE: (f64, f64) = (100.0, 20.0);

/// What the FNV-1a hash starts with, and multiplies by.
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

/// Why what's saved can't be read or written.
#[derive(Debug, thiserror::Error)]
pub enum SavedError {
    /// It's there, but not as yap writes it.
    #[error("can't read what yap saved of this Workspace ({}): {message}", path.display())]
    Read { path: PathBuf, message: String },
    /// The page drew a Layout yap couldn't restore.
    #[error("can't save the Layout: {0}")]
    Layout(&'static str),
    /// The disk refused it.
    #[error("can't save the Workspace's Layout in {}: {message}", path.display())]
    Write { path: PathBuf, message: String },
}

/// Everything saved of one Workspace.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub layout: Option<Node>,
    pub frame: Option<Frame>,
    /// The zoom you chose, in percent, unless it's the Settings'.
    pub zoom: Option<f64>,
}

/// A Layout, or a part of one: a Card, or a Split or Stack of others.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Node {
    Leaf {
        card: Card,
        /// How many Cards you used more recently.
        used: usize,
    },
    Row {
        kids: Vec<Node>,
        sizes: Vec<f64>,
    },
    Col {
        kids: Vec<Node>,
        sizes: Vec<f64>,
    },
    Stack {
        kids: Vec<Node>,
        sizes: Vec<f64>,
    },
}

/// A Card, and what it shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Card {
    Terminal {
        /// The Session it shows, while yap runs.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<u32>,
        /// The Working directory it was last in.
        #[serde(default)]
        dir: Option<PathBuf>,
        /// The Conversation its Agent was in.
        #[serde(default)]
        conversation: Option<Conversation>,
    },
    Viewer {
        /// Its history, and which of it is shown.
        files: Vec<FileName>,
        at: usize,
        #[serde(default)]
        mode: Option<String>,
    },
    History {
        root: String,
        #[serde(default)]
        path: Option<String>,
    },
    Search,
    /// The Find Card.
    Find,
    /// The Settings Card.
    Settings,
    /// A Card of a Plugin with a Backend (ADR 0013), which comes back opened with the same input.
    Plugin {
        name: String,
        #[serde(default)]
        input: serde_json::Value,
    },
}

/// A file, as the page names it: the root of its Place, and its path in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileName {
    pub root: String,
    pub path: String,
}

impl Node {
    /// What's wrong with it, if anything: the page draws only a Layout it could have made.
    fn problem(&self) -> Option<&'static str> {
        match self {
            Self::Leaf { card: Card::Viewer { files, at, .. }, .. } if *at >= files.len() => {
                Some("a Viewer shows no file")
            }
            Self::Leaf { .. } => None,
            Self::Row { kids, sizes } | Self::Col { kids, sizes } | Self::Stack { kids, sizes } => {
                if kids.is_empty() || kids.len() != sizes.len() || !sizes.iter().all(|s| s.is_finite() && *s > 0.0) {
                    return Some("a Split has the wrong sizes");
                }
                kids.iter().find_map(Self::problem)
            }
        }
    }

    /// Calls `f` on every Card.
    fn each_card(&mut self, f: &impl Fn(&mut Card)) {
        match self {
            Self::Leaf { card, .. } => f(card),
            Self::Row { kids, .. } | Self::Col { kids, .. } | Self::Stack { kids, .. } => {
                kids.iter_mut().for_each(|kid| kid.each_card(f));
            }
        }
    }
}

/// Where a window is, in points, and whether it's full screen.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub fullscreen: bool,
}

impl Frame {
    /// This frame, moved onto the first of `screens` when it isn't on any of them. It keeps its
    /// size.
    pub fn on_screen(self, screens: &[Frame]) -> Self {
        let overlap = |a: f64, a_length: f64, b: f64, b_length: f64| (a + a_length).min(b + b_length) - a.max(b);
        let grabbable = |s: &&Frame| {
            overlap(self.x, self.width, s.x, s.width) >= GRABBABLE.0
                && overlap(self.y, GRABBABLE.1, s.y, s.height) >= GRABBABLE.1
        };
        match screens.first() {
            Some(first) if !screens.iter().any(|s| grabbable(&s)) => Self {
                x: first.x + ((first.width - self.width) / 2.0).max(0.0),
                y: first.y + ((first.height - self.height) / 2.0).max(0.0),
                ..self
            },
            _ => self,
        }
    }
}

/// Where yap keeps its own data: `~/Library/Application Support/yap` on macOS, and on Linux `yap` in
/// `$XDG_STATE_HOME` (when it's an absolute path), else `~/.local/state`. A `debug` build uses
/// `yap-dev`, so it can run next to an installed yap.
pub fn data_folder(debug: bool, env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let base = if cfg!(target_os = "macos") {
        Path::new(&env("HOME")?).join("Library/Application Support")
    } else {
        crate::settings::xdg_folder(&env, "XDG_STATE_HOME", ".local/state")?
    };
    Some(base.join(if debug { "yap-dev" } else { "yap" }))
}

/// The entries yap saved, in a folder of its own.
#[derive(Debug, Clone)]
pub struct Store {
    dir: PathBuf,
}

/// An entry on disk: the Workspace it's about is in it, since the file's name is only a hash.
#[derive(Serialize, Deserialize)]
struct Entry<T> {
    workspace: PathBuf,
    saved: T,
}

impl Store {
    /// The entries in `dir`, which needn't exist yet.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// What was saved of `workspace` (its `OpenWorkspace::identity`), if anything.
    pub fn load(&self, workspace: &Path) -> Result<Option<Saved>, SavedError> {
        let path = self.entry(workspace);
        let error = |message: String| SavedError::Read { path: path.clone(), message };
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(error(e.to_string())),
        };
        let entry: Entry<Saved> = serde_json::from_str(&text).map_err(|e| error(e.to_string()))?;
        if entry.workspace != workspace {
            return Ok(None);
        }
        match entry.saved.layout.as_ref().and_then(Node::problem) {
            Some(problem) => Err(error(problem.to_owned())),
            None => Ok(Some(entry.saved)),
        }
    }

    /// The Workspace whose window closed last (#20).
    pub fn closed_last(&self) -> Option<PathBuf> {
        serde_json::from_str(&std::fs::read_to_string(self.closed_last_file()).ok()?).ok()
    }

    /// The Workspaces that have a window open, the one used last first.
    pub fn windows(&self) -> Vec<PathBuf> {
        let read = || serde_json::from_str(&std::fs::read_to_string(self.windows_file()).ok()?).ok();
        read().unwrap_or_default()
    }

    /// Remembers which Workspaces have a window open, the one used last first.
    pub fn set_windows(&self, workspaces: &[PathBuf]) -> Result<(), SavedError> {
        self.write(&self.windows_file(), &workspaces)
    }

    fn save(&self, workspace: &Path, saved: &Saved) -> Result<(), SavedError> {
        self.write(&self.entry(workspace), &Entry { workspace: workspace.to_path_buf(), saved })
    }

    /// Remembers `workspace` as the one whose window closed last.
    pub fn set_closed_last(&self, workspace: &Path) -> Result<(), SavedError> {
        self.write(&self.closed_last_file(), &workspace)
    }

    /// Writes `value` to `path` as a whole, so a crash never leaves half of it.
    fn write(&self, path: &Path, value: &impl Serialize) -> Result<(), SavedError> {
        let error = |message: String| SavedError::Write { path: path.to_path_buf(), message };
        let text = serde_json::to_string_pretty(value).map_err(|e| error(e.to_string()))?;
        let new = path.with_extension("new");
        std::fs::create_dir_all(path.parent().unwrap_or(&self.dir))
            .and_then(|()| std::fs::write(&new, text))
            .and_then(|()| std::fs::rename(&new, path))
            .map_err(|e| error(e.to_string()))
    }

    fn closed_last_file(&self) -> PathBuf {
        self.dir.join("last.json")
    }

    fn windows_file(&self) -> PathBuf {
        self.dir.join("windows.json")
    }

    fn entry(&self, workspace: &Path) -> PathBuf {
        // FNV-1a: a path can be longer than a file's name may be, and this hash never changes.
        let hash = workspace
            .as_os_str()
            .as_encoded_bytes()
            .iter()
            .fold(FNV_OFFSET, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(FNV_PRIME));
        self.dir.join("workspaces").join(format!("{hash:016x}.json"))
    }
}

/// Where a Terminal would pick up again.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RestorePoint {
    /// The Working directory it's in.
    pub dir: Option<PathBuf>,
    /// The Conversation its Agent is in.
    pub conversation: Option<Conversation>,
}

/// Keeps what's saved of the open Workspace up to date.
pub struct Saver {
    store: Store,
    state: Mutex<SaverState>,
    /// What was written last, and for which Workspace. Held while writing, which `state` never is:
    /// the window's events wait for that one.
    written: Mutex<Option<(PathBuf, Saved)>>,
}

struct SaverState {
    now: Saved,
    closed: bool,
}

impl Saver {
    /// A Saver going on from `saved`.
    pub fn new(store: Store, saved: Saved) -> Self {
        Self { store, state: Mutex::new(SaverState { now: saved, closed: false }), written: Mutex::default() }
    }

    /// What's kept of the window now: its Layout as the page last drew it, its place and its zoom.
    pub fn snapshot(&self) -> Saved {
        self.state().now.clone()
    }

    /// The Layout is now `layout`, as the page drew it.
    pub fn set_layout(&self, layout: Node) -> Result<(), SavedError> {
        if let Some(problem) = layout.problem() {
            return Err(SavedError::Layout(problem));
        }
        self.state().now.layout = Some(layout);
        Ok(())
    }

    /// The window is now at `frame`. Full screen, it keeps the place it goes back to.
    pub fn set_frame(&self, frame: Frame) {
        let now = &mut self.state().now.frame;
        *now = match *now {
            Some(before) if frame.fullscreen => Some(Frame { fullscreen: true, ..before }),
            _ => Some(frame),
        };
    }

    /// The zoom is now `zoom`, or the Settings'.
    pub fn set_zoom(&self, zoom: Option<f64>) {
        self.state().now.zoom = zoom;
    }

    /// Saves what changed since the last time, as `workspace`'s. `terminal` says where a Session's
    /// Terminal would pick up again, or `None` when it doesn't know the Session.
    pub fn save(&self, workspace: &Path, terminal: impl Fn(u32) -> Option<RestorePoint>) -> Result<(), SavedError> {
        let mut written = self.written.lock().unwrap_or_else(|e| e.into_inner());
        let mut now = {
            let state = self.state();
            // Nothing's drawn yet, or the window is closing and its Terminals with it.
            if state.closed || state.now.layout.is_none() {
                return Ok(());
            }
            state.now.clone()
        };
        if let Some(layout) = &mut now.layout {
            layout.each_card(&|card| {
                let Card::Terminal { session, dir, conversation } = card else { return };
                // Until its Session runs, it'd pick up where it would have this time.
                if let Some(point) = session.take().and_then(&terminal) {
                    *dir = point.dir.or(dir.take());
                    *conversation = point.conversation;
                }
            });
        }
        let before = written.as_ref().filter(|(of, _)| of == workspace);
        if before.is_some_and(|(_, saved)| *saved == now) {
            return Ok(());
        }
        self.store.save(workspace, &now)?;
        *written = Some((workspace.to_path_buf(), now));
        Ok(())
    }

    /// Saves nothing from here on: yap is quitting, and its Terminals end.
    pub fn close(&self) {
        self.state().closed = true;
    }

    fn state(&self) -> std::sync::MutexGuard<'_, SaverState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}
