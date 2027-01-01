//! The Workspace a window has open: the folder or Workspace file it was opened with, the Settings
//! that apply in it, and the environment of its Terminals. It follows edits to the Workspace file
//! and to your settings file and theme files, and keeps the last good version when one breaks.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

mod settings_card;

use crate::place::PlaceError;
use crate::plugin::Plugins;
use crate::settings::{self, Layer, Settings};
use crate::theme::{self, Appearance, Theme, UserThemes};
use crate::watch::FileWatch;
use crate::workspace::Workspace;
use crate::workspace_file::{Contents, WorkspaceFileError, is_workspace_file, with_folder};

/// How long a file is left alone after a change before yap reads it: an editor's save can be
/// several, with the file gone in between.
const SETTLE: Duration = Duration::from_millis(100);

/// Why a Workspace can't be opened.
#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    /// The folder can't be opened.
    #[error(transparent)]
    Folder(#[from] PlaceError),
    /// The Workspace file can't be opened.
    #[error(transparent)]
    File(#[from] WorkspaceFileError),
    /// Something else than a folder or a Workspace file.
    #[error("{path} isn't a folder or a Workspace file: show a file with `yap open {path}`", path = .0.display())]
    Neither(PathBuf),
    /// Nothing there.
    #[error("there's nothing at {}", .0.display())]
    Missing(PathBuf),
}

/// Hears that the Workspace or the Settings changed, and what to tell you about it.
type Listener = Arc<dyn Fn(Vec<String>) + Send + Sync>;

/// The Workspace a window has open (ADR 0004).
pub struct OpenWorkspace {
    state: Mutex<State>,
    settings_file: Option<PathBuf>,
    /// Your `themes/` folder, next to your settings file, with its links resolved, if it's there.
    themes_folder: Option<PathBuf>,
    listener: Mutex<Option<Listener>>,
    /// Reports edits to the files; `None` where the OS gives no way to watch files.
    watch: Option<FileWatch>,
    /// Opened only to show a file (#24): there are no Folders, and nothing to save or remember.
    empty: bool,
    /// Where the Plugins' declared settings come from, once the app has said (`use_plugins`).
    plugins: Mutex<Option<Arc<Plugins>>>,
}

struct State {
    workspace: Arc<Workspace>,
    contents: Contents,
    /// The Workspace file, unless a folder was opened, and the text last read from it.
    file: Option<(PathBuf, String)>,
    /// What your settings file sets, and the text last read from it.
    user: Layer,
    user_text: Option<String>,
    /// The theme files in your `themes/` folder.
    themes: UserThemes,
    /// Whether the system is in light or dark mode, as the app last said.
    system: Appearance,
    /// What was last said about a Theme that doesn't exist, so it's said once.
    theme_problem: Option<String>,
    /// What to tell you, once someone listens.
    notices: Vec<String>,
}

/// What was read to open a Workspace.
struct Read {
    workspace: Workspace,
    contents: Contents,
    file: Option<(PathBuf, String)>,
    notices: Vec<String>,
}

impl OpenWorkspace {
    /// Opens `path`: a folder, widened to its git repository, or a Workspace file. Your Settings
    /// come from `settings_file`.
    pub fn open(path: &Path, settings_file: Option<PathBuf>) -> Result<Arc<Self>, OpenError> {
        Ok(Self::start(read(path)?, settings_file, false))
    }

    /// What a window shows when it's opened only to show a file (#24), as VS Code's empty window: no
    /// Folders, so no search and no History, and new Terminals start in `home`. Your Settings apply.
    pub fn without_folders(home: &Path, settings_file: Option<PathBuf>) -> Arc<Self> {
        let read = Read {
            workspace: Workspace::without_folders(home),
            contents: Contents::default(),
            file: None,
            notices: Vec::new(),
        };
        Self::start(read, settings_file, true)
    }

    fn start(read: Read, settings_file: Option<PathBuf>, empty: bool) -> Arc<Self> {
        let state = State {
            workspace: Arc::new(read.workspace),
            contents: read.contents,
            file: read.file,
            user: Layer::default(),
            user_text: None,
            themes: UserThemes::default(),
            system: Appearance::Dark,
            theme_problem: None,
            notices: read.notices,
        };
        let themes_folder =
            settings_file.as_deref().and_then(theme::themes_folder).and_then(|folder| folder.canonicalize().ok());
        let (changes, changed) = mpsc::channel();
        let open = Arc::new(Self {
            state: Mutex::new(state),
            settings_file,
            themes_folder,
            listener: Mutex::default(),
            watch: start_watch(changes),
            empty,
            plugins: Mutex::default(),
        });
        if let Some(file) = &open.settings_file {
            open.watch(file);
        }
        if let Some(file) = open.file() {
            open.watch(&file);
        }
        if let (Some(watch), Some(folder)) = (&open.watch, &open.themes_folder)
            && let Err(e) = watch.watch_folder(folder)
        {
            eprintln!("yap: {e}");
        }
        open.reload_settings();
        open.reload_themes();
        open.check_theme();
        let following: Weak<Self> = Arc::downgrade(&open);
        std::thread::spawn(move || {
            while changed.recv().is_ok() {
                while changed.recv_timeout(SETTLE).is_ok() {}
                let Some(open) = following.upgrade() else { return };
                open.reload();
            }
        });
        open
    }

    /// Whether `path` would open: what `yap <path>` checks before it starts yap.
    pub fn check(path: &Path) -> Result<(), OpenError> {
        read(path).map(drop)
    }

    /// Whether the window has no Workspace: it only shows files (#24).
    pub fn is_empty(&self) -> bool {
        self.empty
    }

    /// The Workspace.
    pub fn workspace(&self) -> Arc<Workspace> {
        Arc::clone(&self.state().workspace)
    }

    /// The Workspace file, unless a folder was opened.
    pub fn file(&self) -> Option<PathBuf> {
        self.state().file.as_ref().map(|(path, _)| path.clone())
    }

    /// What tells this Workspace apart from others: its Workspace file, else its folder.
    pub fn identity(&self) -> PathBuf {
        let state = self.state();
        state.file.as_ref().map_or_else(|| state.workspace.root().to_path_buf(), |(path, _)| path.clone())
    }

    /// The Workspace's name: its Workspace file's, else its folder's.
    pub fn name(&self) -> String {
        let identity = self.identity();
        let name = if is_workspace_file(&identity) { identity.file_stem() } else { identity.file_name() };
        name.map_or_else(|| identity.to_string_lossy().into_owned(), |name| name.to_string_lossy().into_owned())
    }

    /// Whether opening `path` would open this Workspace.
    pub fn is(&self, path: &Path) -> Result<bool, OpenError> {
        if self.empty {
            return Ok(false);
        }
        // Its Workspace file may not open any more, with the last good version of it in the window.
        if self.file().is_some_and(|file| path.canonicalize().is_ok_and(|path| path == file)) {
            return Ok(true);
        }
        let read = read(path)?;
        let identity = read.file.map_or_else(|| read.workspace.root().to_path_buf(), |(path, _)| path);
        Ok(identity == self.identity())
    }

    /// The Settings that apply: yours, with the Workspace file's over them.
    pub fn settings(&self) -> Settings {
        let state = self.state();
        state.contents.settings.over(state.user.over_as_yours(Settings::default()))
    }

    /// The Theme the window wears: the one the Settings pick, with the system's appearance as the
    /// app last said.
    pub fn theme(&self) -> Theme {
        let (settings, themes, system) = self.theme_inputs();
        theme::resolve(&themes, &settings.theme, system).0
    }

    /// Every Theme there is: the built-in ones and the ones in your `themes/` folder.
    pub fn themes(&self) -> Vec<Theme> {
        self.state().themes.all()
    }

    /// Whether the Theme in use changes with the system's appearance, so the window's own theme
    /// should follow the system's too.
    pub fn follows_system(&self) -> bool {
        self.settings().theme.follows_system()
    }

    /// Tells the window the system is now in `appearance` (light or dark mode). It's heard like any
    /// other change when the Theme follows it.
    pub fn set_system_appearance(&self, appearance: Appearance) {
        let follows = {
            let mut state = self.state();
            if state.system == appearance {
                return;
            }
            state.system = appearance;
            state.contents.settings.over(state.user.over_as_yours(Settings::default())).theme.follows_system()
        };
        if follows {
            self.tell(Vec::new());
        }
    }

    /// The Settings, the Themes and the system's appearance, as one read.
    pub(crate) fn theme_inputs(&self) -> (Settings, Vec<Theme>, Appearance) {
        let state = self.state();
        let settings = state.contents.settings.over(state.user.over_as_yours(Settings::default()));
        (settings, state.themes.all(), state.system)
    }

    /// The variables of a new Terminal, read now, and what's wrong with the env file.
    pub fn environment(&self) -> (Vec<(String, String)>, Vec<String>) {
        let (contents, file) = {
            let state = self.state();
            (state.contents.clone(), state.file.as_ref().map(|(path, _)| path.clone()))
        };
        file.map(|file| contents.environment(&file)).unwrap_or_default()
    }

    /// Saves the Workspace as the Workspace file `to`, an absolute path, which the window then
    /// belongs to. Over a file that exists only with `force`.
    pub fn save(&self, to: &Path, force: bool) -> Result<(), WorkspaceFileError> {
        if self.empty {
            return Err(WorkspaceFileError::NoWorkspace);
        }
        let error = |message: String| WorkspaceFileError::Save { path: to.to_path_buf(), message };
        // The folder's links are resolved, so paths relative to it lead where they should.
        let folder = to.parent().map(Path::canonicalize).transpose().map_err(|e| error(e.to_string()))?;
        let to = match (folder, to.file_name()) {
            (Some(folder), Some(name)) => folder.join(name),
            _ => return Err(WorkspaceFileError::Extension(to.to_path_buf())),
        };
        let (contents, from) = {
            let state = self.state();
            (state.contents.clone(), state.file.as_ref().map(|(path, _)| path.clone()))
        };
        contents.save(from.as_deref(), &to, force)?;
        let text = std::fs::read_to_string(&to).map_err(|e| error(e.to_string()))?;
        let contents = Contents::parse(&to, &text)?;
        {
            let mut state = self.state();
            state.contents = contents;
            state.file = Some((to.clone(), text));
        }
        if let (Some(from), Some(watch)) = (from, &self.watch) {
            for path in watched_paths(&from) {
                watch.unwatch(&path);
            }
        }
        self.watch(&to);
        self.tell(Vec::new());
        Ok(())
    }

    /// Adds `folder` to the Workspace file, as File › Add Folder to Workspace… does (#26), and opens
    /// the Workspace again at once. A Folder it has already is left as it is.
    pub fn add_folder(&self, folder: &Path) -> Result<(), WorkspaceFileError> {
        let _writing = settings_card::WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let file = self.file().ok_or(WorkspaceFileError::NoFile)?;
        let error = |message: String| WorkspaceFileError::Save { path: file.clone(), message };
        let folder = folder.canonicalize().map_err(|e| error(format!("can't add {}: {e}", folder.display())))?;
        if self.state().contents.folders.iter().any(|f| f.path.canonicalize().is_ok_and(|p| p == folder)) {
            return Ok(());
        }
        let text = std::fs::read_to_string(&file).map_err(|e| error(e.to_string()))?;
        std::fs::write(&file, with_folder(&file, &text, &folder)?).map_err(|e| error(e.to_string()))?;
        // Not waiting for the watcher: the window shows the Folder as soon as the menu closes.
        if self.reload_file() {
            let notices = std::mem::take(&mut self.state().notices);
            self.tell(notices);
        }
        Ok(())
    }

    /// Calls `listener` whenever the Workspace or the Settings change, with what to tell you about
    /// it, and right away if there's something to tell already.
    pub fn listen(&self, listener: impl Fn(Vec<String>) + Send + Sync + 'static) {
        let notices = std::mem::take(&mut self.state().notices);
        if !notices.is_empty() {
            listener(notices);
        }
        *self.listener.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(listener));
    }

    /// Reads the Workspace file and your settings file again, if they changed.
    fn reload(&self) {
        let settings = self.reload_settings();
        let file = self.reload_file();
        let themes = self.reload_themes();
        let said = self.check_theme();
        if settings || file || themes || said {
            let notices = std::mem::take(&mut self.state().notices);
            self.tell(notices);
        }
    }

    /// Reads your settings file again; whether it changed.
    fn reload_settings(&self) -> bool {
        let Some(file) = &self.settings_file else { return false };
        let read = std::fs::read_to_string(file);
        let mut state = self.state();
        let text = match read {
            Ok(text) => Some(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => {
                state.notices.push(format!("can't read {}: {e}", file.display()));
                return true;
            }
        };
        if text == state.user_text {
            return false;
        }
        match settings::parse(text.as_deref().unwrap_or("{}")) {
            Ok((layer, problems)) => {
                state.user = layer;
                state.notices.extend(problems.into_iter().map(|p| format!("{}: {p}", file.display())));
            }
            Err(e) => state.notices.push(format!("can't use {}: {e}. yap keeps the Settings it had", file.display())),
        }
        state.user_text = text;
        true
    }

    /// Reads your theme files again; whether any changed.
    fn reload_themes(&self) -> bool {
        let Some(folder) = &self.themes_folder else { return false };
        let mut state = self.state();
        let mut notices = Vec::new();
        let changed = state.themes.reload(folder, &mut notices);
        state.notices.extend(notices);
        changed
    }

    /// Says once that the Settings name a Theme there isn't; whether it did.
    fn check_theme(&self) -> bool {
        let (settings, themes, system) = self.theme_inputs();
        let problem = theme::resolve(&themes, &settings.theme, system).1;
        let mut state = self.state();
        if problem == state.theme_problem {
            return false;
        }
        state.theme_problem.clone_from(&problem);
        let said = problem.is_some();
        state.notices.extend(problem);
        said
    }

    /// Reads the Workspace file again; whether it changed.
    fn reload_file(&self) -> bool {
        let Some((path, before)) = self.state().file.clone() else { return false };
        let read = std::fs::read_to_string(&path);
        if read.as_ref().is_ok_and(|text| *text == before) {
            return false;
        }
        // Without the lock: opening it runs git.
        let opened = match &read {
            Ok(text) => open_contents(&path, text).map_err(|e| e.to_string()),
            Err(e) => Err(format!("can't read {}: {e}", path.display())),
        };
        let mut state = self.state();
        // Saved as another one meanwhile.
        if state.file.as_ref().is_none_or(|(now, _)| *now != path) {
            return false;
        }
        if let Ok(text) = read {
            state.file = Some((path, text));
        }
        match opened {
            Ok((workspace, contents, notices)) => {
                state.workspace = Arc::new(workspace);
                state.contents = contents;
                state.notices.extend(notices);
            }
            Err(e) => state.notices.push(format!("{e}. yap keeps the Workspace as it was")),
        }
        true
    }

    fn tell(&self, notices: Vec<String>) {
        // Without the lock: what hears it may tell the window more (the system's appearance, say).
        let listener = self.listener.lock().unwrap_or_else(|e| e.into_inner()).clone();
        match listener {
            Some(listener) => listener(notices),
            None => self.state().notices.extend(notices),
        }
    }

    /// Starts following edits to `file`. Best effort: without it, they apply at the next launch.
    fn watch(&self, file: &Path) {
        let Some(watch) = &self.watch else { return };
        for path in watched_paths(file) {
            if let Err(e) = watch.watch(&path) {
                eprintln!("yap: {e}");
            }
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Reads what opening `path` takes.
fn read(path: &Path) -> Result<Read, OpenError> {
    if path.is_dir() {
        let workspace = Workspace::of_folder(path)?;
        let contents = Contents::of_folder(workspace.root());
        return Ok(Read { workspace, contents, file: None, notices: Vec::new() });
    }
    if !path.exists() {
        return Err(OpenError::Missing(path.to_path_buf()));
    }
    if !is_workspace_file(path) {
        return Err(OpenError::Neither(path.to_path_buf()));
    }
    let error = |e: std::io::Error| WorkspaceFileError::Open { path: path.to_path_buf(), message: e.to_string() };
    let path = path.canonicalize().map_err(error)?;
    let text = std::fs::read_to_string(&path).map_err(error)?;
    let (workspace, contents, notices) = open_contents(&path, &text)?;
    Ok(Read { workspace, contents, file: Some((path, text)), notices })
}

/// The Workspace of the Workspace file at `path`, holding `text`, what it says, and what to tell
/// you about it.
fn open_contents(path: &Path, text: &str) -> Result<(Workspace, Contents, Vec<String>), OpenError> {
    let contents = Contents::parse(path, text)?;
    let workspace = Workspace::new(contents.folders.clone())
        .map_err(|e| WorkspaceFileError::Open { path: path.to_path_buf(), message: format!("its root: {e}") })?
        .ignoring(&contents.ignore);
    let mut notices: Vec<String> = contents.problems.iter().map(|p| format!("{}: {p}", path.display())).collect();
    let missing = contents.folders.iter().filter(|folder| !folder.path.is_dir());
    notices.extend(missing.map(|f| format!("the Folder {} doesn't exist: it joins once it does", f.path.display())));
    Ok((workspace, contents, notices))
}

/// Watches for edits, reporting each to `changes`. `None`, saying so, when the OS can't.
fn start_watch(changes: Sender<()>) -> Option<FileWatch> {
    let on_change = move |_: &Path| {
        // Best effort: nobody hears it only once the Workspace is closed.
        let _ = changes.send(());
    };
    FileWatch::new(on_change).inspect_err(|e| eprintln!("yap: {e}")).ok()
}

/// The paths an edit to `file` shows up at: where it is, and, when it's a link, where it leads.
fn watched_paths(file: &Path) -> Vec<PathBuf> {
    let folder = file.parent().and_then(|folder| folder.canonicalize().ok());
    let mut paths: Vec<PathBuf> =
        folder.zip(file.file_name()).map(|(folder, name)| folder.join(name)).into_iter().collect();
    paths.extend(file.canonicalize().ok().filter(|target| !paths.contains(target)));
    paths
}
