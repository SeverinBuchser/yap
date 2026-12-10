//! A Place: one folder a Workspace reads files from (a Folder, a submodule, or a Worktree's copy of
//! either), its files, and their Changes since the last commit.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

/// The largest file yap reads: bigger ones are logs or build output, not something to read beside
/// the Session, and the page would have to hold all of it.
pub(crate) const MAX_FILE: u64 = 8 * 1024 * 1024;

/// How many files a Place outside git lists at most, so one opened on a huge folder (the home
/// folder, say) still answers quickly.
const MAX_LISTED: usize = 20_000;

/// Folders a Place outside git doesn't list: dependencies and build output, which nobody opens
/// by name and which can hold most of the files.
const SKIPPED_FOLDERS: &[&str] = &["node_modules", "target"];

/// How a file differs from its last commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// New since the last commit, whether git tracks it yet or not.
    Added,
    /// In the last commit, and different now.
    Modified,
    /// In the last commit, and gone now.
    Deleted,
}

/// A file in a Place: its path inside it, with `/` between folders, and its Change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceFile {
    pub path: String,
    pub change: Option<Change>,
}

/// Why a Place couldn't be found or couldn't give a file.
#[derive(Debug, thiserror::Error)]
pub enum PlaceError {
    /// The folder doesn't exist, or isn't a folder.
    #[error("can't open {}: it isn't a folder", .0.display())]
    NotAFolder(PathBuf),
    /// A Workspace needs a root.
    #[error("a Workspace needs at least one Folder")]
    NoFolders,
    /// The Place left the Workspace: its Worktree was removed, say.
    #[error("this file is gone: {} isn't in the Workspace any more", .0.display())]
    Gone(PathBuf),
    /// The path leaves the Place (`..`, an absolute path, or a link pointing out of it).
    #[error("{0} is outside the Workspace")]
    Outside(String),
    /// The file isn't there any more.
    #[error("{0} is gone")]
    Missing(String),
    /// The file can't be read.
    #[error("can't read {path}: {message}")]
    Read { path: String, message: String },
    /// The file is larger than yap shows.
    #[error("{path} is too large to show ({size} bytes, and the limit is {MAX_FILE})")]
    TooLarge { path: String, size: u64 },
    /// What should name a commit isn't a commit hash.
    #[error("{0} isn't a commit")]
    NotACommit(String),
    /// git failed to run, or failed on a repository it found itself.
    #[error("can't ask git about the Workspace: {0}")]
    Git(String),
}

/// A folder a Workspace reads files from. Every path it takes is relative to its root, and it
/// refuses paths that lead out of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    root: PathBuf,
    /// Where the root is inside its git checkout: empty at the top, else ending in `/`. `None`
    /// outside git.
    prefix: Option<String>,
}

impl Place {
    /// The Place `dir` is in: the top of the git checkout it's in, or `dir` itself when it isn't in
    /// one, or git isn't installed.
    pub fn find(dir: &Path) -> Result<Self, PlaceError> {
        let place = Self::at(dir)?;
        match git(&place.root, &["rev-parse", "--show-toplevel"]) {
            Ok(top) => Self::at(&path_in(&top)),
            Err(_) => Ok(place),
        }
    }

    /// The Place that's exactly `dir`, even below the top of its git checkout.
    pub fn at(dir: &Path) -> Result<Self, PlaceError> {
        let not_a_folder = || PlaceError::NotAFolder(dir.to_path_buf());
        // git may print a path through a link, so every root has its links resolved.
        let root = dir.canonicalize().map_err(|_| not_a_folder())?;
        if !root.is_dir() {
            return Err(not_a_folder());
        }
        let prefix = git(&root, &["rev-parse", "--is-inside-work-tree", "--show-prefix"]).ok().and_then(|printed| {
            let printed = String::from_utf8_lossy(&printed).into_owned();
            let (inside, prefix) = printed.split_once('\n')?;
            (inside == "true").then(|| prefix.trim_end_matches('\n').to_owned())
        });
        Ok(Self { root, prefix })
    }

    /// The Place's folder, with every link resolved.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Whether the Place is in a git checkout (and git is installed).
    pub fn in_git(&self) -> bool {
        self.prefix.is_some()
    }

    /// Whether the Place is below the top of its git checkout.
    pub(crate) fn below_top(&self) -> bool {
        self.prefix.as_ref().is_some_and(|prefix| !prefix.is_empty())
    }

    /// Where the root is inside its git checkout: empty at the top and outside git.
    pub(crate) fn prefix(&self) -> &str {
        self.prefix.as_deref().unwrap_or_default()
    }

    /// Every file in the Place, sorted by path. In git: the files git tracks or would track
    /// (ignored ones left out) and deleted ones still in the last commit. Outside git: the files
    /// under the root, without hidden folders, `node_modules` or `target`, and at most
    /// `MAX_LISTED`.
    pub fn files(&self) -> Result<Vec<PlaceFile>, PlaceError> {
        if !self.in_git() {
            let mut files = Vec::new();
            list_folder(&self.root, "", &mut files);
            files.sort();
            return Ok(files.into_iter().map(|path| PlaceFile { path, change: None }).collect());
        }
        let listed = git(&self.root, &["ls-files", "-z", "--cached", "--others", "--exclude-standard"])?;
        let mut files: BTreeMap<String, Option<Change>> =
            // A repository inside this one that isn't a submodule is listed as a folder.
            split_nul(&listed).filter(|path| !path.ends_with('/')).map(|path| (path.to_owned(), None)).collect();
        for (path, change) in self.changes(&[])? {
            files.insert(path, Some(change));
        }
        Ok(files.into_iter().map(|(path, change)| PlaceFile { path, change }).collect())
    }

    /// The Change of the file at `path`, or `None` when it's the same as in the last commit (or the
    /// Place isn't in git).
    pub fn change(&self, path: &str) -> Result<Option<Change>, PlaceError> {
        let path = relative(path)?;
        if !self.in_git() {
            return Ok(None);
        }
        Ok(self.changes(&[path])?.into_iter().find(|(changed, _)| changed == path).map(|(_, change)| change))
    }

    /// The bytes of the file at `path`. Refuses a path outside the Place, through `..` or
    /// through a link, and a file larger than `MAX_FILE`.
    pub fn read(&self, path: &str) -> Result<Vec<u8>, PlaceError> {
        let full = self.existing(path)?;
        let read_error = |e: std::io::Error| PlaceError::Read { path: path.to_owned(), message: e.to_string() };
        let size = full.metadata().map_err(read_error)?.len();
        if size > MAX_FILE {
            return Err(PlaceError::TooLarge { path: path.to_owned(), size });
        }
        std::fs::read(&full).map_err(read_error)
    }

    /// The bytes the file at `path` had in the last commit, or `None` when it wasn't in it (or the
    /// Place isn't in git, or has no commit yet).
    pub fn original(&self, path: &str) -> Result<Option<Vec<u8>>, PlaceError> {
        let path = relative(path)?;
        if !self.in_git() {
            return Ok(None);
        }
        // `HEAD:path` fails both when the path isn't in HEAD and when there's no HEAD yet: in both
        // cases there's nothing to compare against.
        Ok(git(&self.root, &["show", &format!("HEAD:./{path}")]).ok())
    }

    /// Where the file at `path` is on disk, for watching it. The file needn't exist.
    pub fn full_path(&self, path: &str) -> Result<PathBuf, PlaceError> {
        Ok(self.root.join(relative(path)?))
    }

    /// The file at `path`, which must exist and be inside the Place once links are resolved.
    fn existing(&self, path: &str) -> Result<PathBuf, PlaceError> {
        let full = self.full_path(path)?;
        let full = full.canonicalize().map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => PlaceError::Missing(path.to_owned()),
            _ => PlaceError::Read { path: path.to_owned(), message: e.to_string() },
        })?;
        if !full.starts_with(&self.root) {
            return Err(PlaceError::Outside(path.to_owned()));
        }
        Ok(full)
    }

    /// The Changes git reports, for `paths` only when there are any.
    pub(crate) fn changes(&self, paths: &[&str]) -> Result<Vec<(String, Change)>, PlaceError> {
        let mut args = vec!["status", "--porcelain=v1", "-z", "--untracked-files=all", "--"];
        if paths.is_empty() {
            args.push(".");
        }
        args.extend_from_slice(paths);
        let status = git(&self.root, &args)?;
        let mut entries = split_nul(&status);
        let mut changes: Vec<(String, Change)> = Vec::new();
        // git names every path from the top of the checkout, also in a folder below it.
        let mut push = |path: &str, change| {
            if let Some(inside) = path.strip_prefix(self.prefix()).filter(|inside| !inside.ends_with('/')) {
                changes.push((inside.to_owned(), change));
            }
        };
        // Each entry is `XY path`: X for the index, Y for the working tree, `??` when untracked.
        // A rename or copy is followed by an entry holding the path it came from.
        while let Some(entry) = entries.next() {
            let (Some(code), Some(path)) = (entry.get(..2), entry.get(3..)) else { continue };
            let change = match code {
                "??" => Change::Added,
                _ if code.contains('D') => Change::Deleted,
                _ if code.starts_with('A') || code.starts_with('R') || code.starts_with('C') => Change::Added,
                _ => Change::Modified,
            };
            if code.starts_with('R') || code.starts_with('C') {
                let from = entries.next();
                if let (Some(from), true) = (from, code.starts_with('R')) {
                    push(from, Change::Deleted);
                }
            }
            push(path, change);
        }
        Ok(changes)
    }
}

/// `path` as a relative path that stays inside the folder it's joined to: no `..`, and not
/// absolute.
pub(crate) fn relative(path: &str) -> Result<&str, PlaceError> {
    let stays_inside = !path.is_empty() && Path::new(path).components().all(|c| matches!(c, Component::Normal(_)));
    if stays_inside { Ok(path) } else { Err(PlaceError::Outside(path.to_owned())) }
}

/// Adds the files in `folder` (whose path in the Place is `prefix`) to `files`, up to `MAX_LISTED`.
/// Best effort: a folder it can't read is skipped, since a listing for a file search is still
/// useful without it.
fn list_folder(folder: &Path, prefix: &str, files: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        if files.len() >= MAX_LISTED {
            return;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(kind) = entry.file_type() else { continue };
        let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
        if kind.is_dir() {
            if !name.starts_with('.') && !SKIPPED_FOLDERS.contains(&name.as_str()) {
                list_folder(&entry.path(), &path, files);
            }
        } else if kind.is_file() {
            files.push(path);
        }
    }
}

/// The path git printed on one line.
pub(crate) fn path_in(printed: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(printed).trim_end_matches('\n'))
}

/// Runs git in `dir` and returns what it printed, or what went wrong.
pub(crate) fn git(dir: &Path, args: &[&str]) -> Result<Vec<u8>, PlaceError> {
    let output = Command::new("git")
        // Reading only: never make an Agent's own git command wait for a lock.
        .env("GIT_OPTIONAL_LOCKS", "0")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| PlaceError::Git(format!("git didn't run: {e}")))?;
    if !output.status.success() {
        return Err(PlaceError::Git(String::from_utf8_lossy(&output.stderr).trim().to_owned()));
    }
    Ok(output.stdout)
}

/// The NUL-separated entries git prints with `-z`, as text.
pub(crate) fn split_nul(bytes: &[u8]) -> impl Iterator<Item = &str> {
    bytes.split(|b| *b == 0).filter(|entry| !entry.is_empty()).filter_map(|entry| std::str::from_utf8(entry).ok())
}
