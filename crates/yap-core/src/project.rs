//! A Project: the folder yap opens files from (the git repository a Working directory is in, or the
//! Working directory itself), its files, and their Changes since the last commit.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

/// The largest file yap reads: bigger ones are logs or build output, not something to read beside
/// the Session, and the page would have to hold all of it.
const MAX_FILE: u64 = 8 * 1024 * 1024;

/// How many files a Project outside git lists at most, so one opened on a huge folder (the home
/// folder, say) still answers quickly.
const MAX_LISTED: usize = 20_000;

/// Folders a Project outside git doesn't list: dependencies and build output, which nobody opens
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

/// A file in a Project: its path inside the Project, with `/` between folders, and its Change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFile {
    pub path: String,
    pub change: Option<Change>,
}

/// Why a Project couldn't be found or couldn't give a file.
#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    /// The folder doesn't exist, or isn't a folder.
    #[error("can't open {0} as a Project: it isn't a folder")]
    NotAFolder(PathBuf),
    /// The path leaves the Project (`..`, an absolute path, or a link pointing out of it).
    #[error("{0} is outside the Project")]
    Outside(String),
    /// The file is gone or can't be read.
    #[error("can't read {path}: {message}")]
    Read { path: String, message: String },
    /// The file is larger than yap shows.
    #[error("{path} is too large to show ({size} bytes, and the limit is {MAX_FILE})")]
    TooLarge { path: String, size: u64 },
    /// What should name a commit isn't a commit hash.
    #[error("{0} isn't a commit")]
    NotACommit(String),
    /// git failed to run, or failed on a repository it found itself.
    #[error("can't ask git about the Project: {0}")]
    Git(String),
}

/// A folder yap opens files from. Every path it takes is relative to its root, and it refuses
/// paths that lead out of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    root: PathBuf,
    git: bool,
}

impl Project {
    /// The Project `dir` is in: the top of the git repository it's in, or `dir` itself when it
    /// isn't in one, or git isn't installed.
    pub fn find(dir: &Path) -> Result<Self, ProjectError> {
        let dir = dir.canonicalize().map_err(|_| ProjectError::NotAFolder(dir.to_path_buf()))?;
        if !dir.is_dir() {
            return Err(ProjectError::NotAFolder(dir));
        }
        let Ok(top) = git(&dir, &["rev-parse", "--show-toplevel"]) else {
            return Ok(Self { root: dir, git: false });
        };
        let top = PathBuf::from(String::from_utf8_lossy(&top).trim_end_matches('\n'));
        // git may print the root through a link the working directory didn't use.
        let root = top.canonicalize().unwrap_or(top);
        Ok(Self { root, git: true })
    }

    /// The Project's folder, with every link resolved.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Whether the Project is a git repository (and git is installed).
    pub fn in_git(&self) -> bool {
        self.git
    }

    /// Every file in the Project, sorted by path. In git: the files git tracks or would track
    /// (ignored ones left out) and deleted ones still in the last commit. Outside git: the files
    /// under the root, without hidden folders, `node_modules` or `target`, and at most
    /// `MAX_LISTED`.
    pub fn files(&self) -> Result<Vec<ProjectFile>, ProjectError> {
        if !self.git {
            let mut files = Vec::new();
            list_folder(&self.root, "", &mut files);
            files.sort();
            return Ok(files.into_iter().map(|path| ProjectFile { path, change: None }).collect());
        }
        let listed = git(&self.root, &["ls-files", "-z", "--cached", "--others", "--exclude-standard"])?;
        let mut files: BTreeMap<String, Option<Change>> =
            split_nul(&listed).map(|path| (path.to_owned(), None)).collect();
        for (path, change) in self.changes(&[])? {
            files.insert(path, Some(change));
        }
        Ok(files.into_iter().map(|(path, change)| ProjectFile { path, change }).collect())
    }

    /// The Change of the file at `path`, or `None` when it's the same as in the last commit (or the
    /// Project isn't in git).
    pub fn change(&self, path: &str) -> Result<Option<Change>, ProjectError> {
        let path = relative(path)?;
        if !self.git {
            return Ok(None);
        }
        Ok(self.changes(&[path])?.into_iter().find(|(changed, _)| changed == path).map(|(_, change)| change))
    }

    /// The bytes of the file at `path`. Refuses a path outside the Project, through `..` or
    /// through a link, and a file larger than `MAX_FILE`.
    pub fn read(&self, path: &str) -> Result<Vec<u8>, ProjectError> {
        let full = self.existing(path)?;
        let read_error = |e: std::io::Error| ProjectError::Read { path: path.to_owned(), message: e.to_string() };
        let size = full.metadata().map_err(read_error)?.len();
        if size > MAX_FILE {
            return Err(ProjectError::TooLarge { path: path.to_owned(), size });
        }
        std::fs::read(&full).map_err(read_error)
    }

    /// The bytes the file at `path` had in the last commit, or `None` when it wasn't in it (or the
    /// Project isn't in git, or has no commit yet).
    pub fn original(&self, path: &str) -> Result<Option<Vec<u8>>, ProjectError> {
        let path = relative(path)?;
        if !self.git {
            return Ok(None);
        }
        // `HEAD:path` fails both when the path isn't in HEAD and when there's no HEAD yet: in both
        // cases there's nothing to compare against.
        Ok(git(&self.root, &["show", &format!("HEAD:{path}")]).ok())
    }

    /// Where the file at `path` is on disk, for watching it. The file needn't exist.
    pub fn full_path(&self, path: &str) -> Result<PathBuf, ProjectError> {
        Ok(self.root.join(relative(path)?))
    }

    /// The Project path of `printed`, a path a Program printed while in `from`, if it names a file
    /// in this Project: relative to `from` or to the root, absolute, or starting with `~/`.
    /// `None` for anything else (a folder, a file outside the Project, or no file at all).
    pub fn locate(&self, printed: &str, from: &Path) -> Option<String> {
        let printed = printed.strip_prefix("./").unwrap_or(printed);
        let candidates: Vec<PathBuf> = if let Some(home_relative) = printed.strip_prefix("~/") {
            vec![PathBuf::from(std::env::var_os("HOME")?).join(home_relative)]
        } else if Path::new(printed).is_absolute() {
            vec![PathBuf::from(printed)]
        } else {
            vec![from.join(printed), self.root.join(printed)]
        };
        candidates.into_iter().find_map(|candidate| {
            let full = candidate.canonicalize().ok().filter(|full| full.is_file())?;
            let inside = full.strip_prefix(&self.root).ok()?;
            Some(inside.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"))
        })
    }

    /// The Project path of `full`, an absolute path, once links are resolved: inside the Project,
    /// and not the root itself. The file needn't exist (the History of a deleted file).
    pub fn path_of(&self, full: &Path) -> Result<String, ProjectError> {
        let outside = || ProjectError::Outside(full.display().to_string());
        // Links are resolved in the part that exists; the rest is taken as written.
        let mut existing = full;
        let mut rest = Vec::new();
        while !existing.exists() {
            rest.push(existing.file_name().ok_or_else(outside)?);
            existing = existing.parent().ok_or_else(outside)?;
        }
        let mut resolved = existing.canonicalize().map_err(|_| outside())?;
        for part in rest.into_iter().rev() {
            resolved.push(part);
        }
        let inside = resolved.strip_prefix(&self.root).map_err(|_| outside())?;
        let parts = inside
            .components()
            .map(|c| match c {
                Component::Normal(part) => Ok(part.to_string_lossy()),
                _ => Err(outside()),
            })
            .collect::<Result<Vec<_>, _>>()?;
        if parts.is_empty() {
            return Err(outside());
        }
        Ok(parts.join("/"))
    }

    /// The file at `path`, which must exist and be inside the Project once links are resolved.
    fn existing(&self, path: &str) -> Result<PathBuf, ProjectError> {
        let full = self.full_path(path)?;
        let full =
            full.canonicalize().map_err(|e| ProjectError::Read { path: path.to_owned(), message: e.to_string() })?;
        if !full.starts_with(&self.root) {
            return Err(ProjectError::Outside(path.to_owned()));
        }
        Ok(full)
    }

    /// The Changes git reports, for `paths` only when there are any.
    pub(crate) fn changes(&self, paths: &[&str]) -> Result<Vec<(String, Change)>, ProjectError> {
        let mut args = vec!["status", "--porcelain=v1", "-z", "--untracked-files=all", "--"];
        args.extend_from_slice(paths);
        let status = git(&self.root, &args)?;
        let mut entries = split_nul(&status);
        let mut changes = Vec::new();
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
                    changes.push((from.to_owned(), Change::Deleted));
                }
            }
            changes.push((path.to_owned(), change));
        }
        Ok(changes)
    }
}

/// `path` as a relative path that stays inside the folder it's joined to: no `..`, and not
/// absolute.
pub(crate) fn relative(path: &str) -> Result<&str, ProjectError> {
    let stays_inside = !path.is_empty() && Path::new(path).components().all(|c| matches!(c, Component::Normal(_)));
    if stays_inside { Ok(path) } else { Err(ProjectError::Outside(path.to_owned())) }
}

/// Adds the files in `folder` (whose Project path is `prefix`) to `files`, up to `MAX_LISTED`.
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

/// Runs git in `dir` and returns what it printed, or what went wrong.
pub(crate) fn git(dir: &Path, args: &[&str]) -> Result<Vec<u8>, ProjectError> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| ProjectError::Git(format!("git didn't run: {e}")))?;
    if !output.status.success() {
        return Err(ProjectError::Git(String::from_utf8_lossy(&output.stderr).trim().to_owned()));
    }
    Ok(output.stdout)
}

/// The NUL-separated entries git prints with `-z`, as text.
pub(crate) fn split_nul(bytes: &[u8]) -> impl Iterator<Item = &str> {
    bytes.split(|b| *b == 0).filter(|entry| !entry.is_empty()).filter_map(|entry| std::str::from_utf8(entry).ok())
}
