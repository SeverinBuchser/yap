//! A Place's History: its commits, newest first, the files each one changed, and the
//! uncommitted Changes on top of them, read from git.

use crate::place::{Change, Place, PlaceError, git, relative, split_nul};

/// How many commits a History lists at most: enough to scroll back through a long session's work,
/// few enough that git answers at once on a large repository.
pub const MAX_COMMITS: usize = 300;

/// Separates the fields of one commit in what `git log` prints (ASCII unit separator).
const FIELD: char = '\u{1f}';
/// Separates commits in what `git log` prints (ASCII record separator).
const RECORD: char = '\u{1e}';

/// One commit of a Place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    /// The full hash, which names the commit in every other call.
    pub hash: String,
    /// The abbreviated hash git would show.
    pub short: String,
    pub author: String,
    /// When it was authored, in ISO 8601 with its offset.
    pub date: String,
    /// The first line of the message.
    pub subject: String,
    /// The rest of the message, without the blank line after the subject. Empty when there's none.
    pub body: String,
    /// The branches and tags pointing at it, as `git log --decorate` names them (`HEAD -> main`,
    /// `origin/main`, `tag: v1`).
    pub refs: Vec<String>,
    /// Whether it's a first commit, with nothing before it.
    pub root: bool,
}

/// A file a commit (or the uncommitted Changes) touched, and by how many lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitFile {
    pub path: String,
    pub change: Change,
    /// Lines added and removed, or `None` for a binary file.
    pub lines: Option<(u32, u32)>,
}

impl Place {
    /// The full hash of the commit `name` names (a hash, abbreviated or not, a branch, a tag).
    pub fn commit(&self, name: &str) -> Result<String, PlaceError> {
        // `--end-of-options` stops a name starting with `-` from being read as an option.
        let revision = format!("{name}^{{commit}}");
        let hash = git(self.root(), &["rev-parse", "--verify", "--quiet", "--end-of-options", &revision])
            .map_err(|_| PlaceError::NotACommit(name.to_owned()))?;
        Ok(String::from_utf8_lossy(&hash).trim().to_owned())
    }

    /// The Place's commits, newest first, at most `MAX_COMMITS`. With `path`, only the commits
    /// that changed that file. Empty outside git, and in a repository with no commit yet.
    pub fn log(&self, path: Option<&str>) -> Result<Vec<Commit>, PlaceError> {
        if !self.in_git() || !self.has_commits() {
            return Ok(Vec::new());
        }
        let format = format!("--format=%H{FIELD}%h{FIELD}%an{FIELD}%aI{FIELD}%P{FIELD}%D{FIELD}%s{FIELD}%b{RECORD}");
        let limit = format!("--max-count={MAX_COMMITS}");
        let mut args = vec!["log", format.as_str(), limit.as_str(), "--"];
        match path {
            Some(path) => args.push(relative(path)?),
            // Below its checkout's top, the History is that folder's.
            None if self.below_top() => args.push("."),
            None => {}
        }
        let printed = git(self.root(), &args)?;
        Ok(String::from_utf8_lossy(&printed).split(RECORD).filter_map(parse_commit).collect())
    }

    /// The files commit `hash` changed, compared with the commit before it (its first parent, for a
    /// merge). A first commit added every file it holds.
    pub fn commit_files(&self, hash: &str) -> Result<Vec<CommitFile>, PlaceError> {
        let hash = commit_hash(hash)?;
        let parent = format!("{hash}^");
        let has_parent =
            git(self.root(), &["rev-parse", "--verify", "--quiet", &format!("{parent}^{{commit}}")]).is_ok();
        // `--root` makes a first commit show its files as added; a merge is compared with its first
        // parent, as `git log --first-parent` would show it.
        let trees: Vec<&str> = if has_parent { vec![parent.as_str(), hash] } else { vec!["--root", hash] };
        let tree_diff = |format: &str| {
            let mut args = vec!["diff-tree", "-r", "-z", "--no-renames", "--no-commit-id", "--relative", format];
            args.extend_from_slice(&trees);
            git(self.root(), &args)
        };
        let names = tree_diff("--name-status")?;
        let counts = tree_diff("--numstat")?;
        Ok(combine(&names, &counts))
    }

    /// The uncommitted Changes, as files with their lines added and removed since the last commit.
    /// Empty outside git, or when nothing changed.
    pub fn uncommitted(&self) -> Result<Vec<CommitFile>, PlaceError> {
        if !self.in_git() {
            return Ok(Vec::new());
        }
        let changes = self.changes(&[])?;
        // Tracked files, against HEAD (none without a commit); untracked ones are counted here.
        let counts = if self.has_commits() {
            git(self.root(), &["diff", "HEAD", "-z", "--no-renames", "--relative", "--numstat"])?
        } else {
            Vec::new()
        };
        let counted = numstat(&counts);
        let mut files: Vec<CommitFile> = changes
            .into_iter()
            .map(|(path, change)| {
                let lines = match counted.iter().find(|(counted, _)| *counted == path) {
                    Some((_, lines)) => *lines,
                    None => self.read(&path).ok().and_then(|bytes| added_lines(&bytes)),
                };
                CommitFile { path, change, lines }
            })
            .collect();
        files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(files)
    }

    /// The bytes of the file at `path` as commit `hash` left it, or `None` when it wasn't in that
    /// commit.
    pub fn read_at(&self, hash: &str, path: &str) -> Result<Option<Vec<u8>>, PlaceError> {
        let (hash, path) = (commit_hash(hash)?, relative(path)?);
        Ok(git(self.root(), &["show", &format!("{hash}:./{path}")]).ok())
    }

    /// The bytes of the file at `path` just before commit `hash`, or `None` when it wasn't there
    /// (it was added, or `hash` is a first commit).
    pub fn read_before(&self, hash: &str, path: &str) -> Result<Option<Vec<u8>>, PlaceError> {
        let (hash, path) = (commit_hash(hash)?, relative(path)?);
        Ok(git(self.root(), &["show", &format!("{hash}^:./{path}")]).ok())
    }

    /// The branch checked out, or the abbreviated commit when none is (a detached HEAD). `None`
    /// outside git and before the first commit.
    pub fn branch(&self) -> Option<String> {
        if !self.in_git() {
            return None;
        }
        let name = git(self.root(), &["symbolic-ref", "--short", "-q", "HEAD"])
            .or_else(|_| git(self.root(), &["rev-parse", "--short", "HEAD"]))
            .ok()?;
        let name = String::from_utf8_lossy(&name).trim().to_owned();
        (!name.is_empty()).then_some(name)
    }

    /// Whether HEAD names a commit: a repository just made with `git init` has none.
    fn has_commits(&self) -> bool {
        git(self.root(), &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok()
    }
}

/// `hash` if it can only name a commit: hexadecimal, as git prints it. Anything else (a branch
/// name, or an option such as `--output=…`) is refused, since it came from the page.
fn commit_hash(hash: &str) -> Result<&str, PlaceError> {
    let hex = (4..=64).contains(&hash.len()) && hash.bytes().all(|b| b.is_ascii_hexdigit());
    if hex { Ok(hash) } else { Err(PlaceError::NotACommit(hash.to_owned())) }
}

/// One commit from what `git log` printed with the format in `Place::log`.
fn parse_commit(record: &str) -> Option<Commit> {
    let record = record.trim_start_matches('\n');
    let mut fields = record.split(FIELD);
    let mut next = || fields.next().map(str::to_owned);
    let (hash, short, author, date, parents, refs, subject) =
        (next()?, next()?, next()?, next()?, next()?, next()?, next()?);
    let body = next().unwrap_or_default().trim_end().to_owned();
    let refs = refs.split(", ").filter(|r| !r.is_empty()).map(str::to_owned).collect();
    Some(Commit { hash, short, author, date, subject, body, refs, root: parents.is_empty() })
}

/// The files `git diff-tree --name-status -z` printed in `names`, with their line counts from the
/// `--numstat -z` output in `counts`.
fn combine(names: &[u8], counts: &[u8]) -> Vec<CommitFile> {
    let counted = numstat(counts);
    let mut entries = split_nul(names);
    let mut files = Vec::new();
    while let (Some(code), Some(path)) = (entries.next(), entries.next()) {
        let change = match code.chars().next() {
            Some('A') => Change::Added,
            Some('D') => Change::Deleted,
            _ => Change::Modified,
        };
        let lines = counted.iter().find(|(counted, _)| counted == path).and_then(|(_, lines)| *lines);
        files.push(CommitFile { path: path.to_owned(), change, lines });
    }
    files
}

/// The `(path, lines)` pairs of `--numstat -z` output: `added\tremoved\tpath`, with `-` for both
/// counts of a binary file.
fn numstat(bytes: &[u8]) -> Vec<(String, Option<(u32, u32)>)> {
    split_nul(bytes)
        .filter_map(|entry| {
            let mut parts = entry.splitn(3, '\t');
            let (added, removed, path) = (parts.next()?, parts.next()?, parts.next()?);
            let lines = added.parse().ok().zip(removed.parse().ok());
            Some((path.to_owned(), lines))
        })
        .collect()
}

/// How many lines a new file adds, or `None` when it's binary (a NUL byte near the start, as git
/// decides).
fn added_lines(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.iter().take(8000).any(|b| *b == 0) {
        return None;
    }
    let newlines = bytes.iter().filter(|b| **b == b'\n').count();
    let last_unterminated = bytes.last().is_some_and(|b| *b != b'\n');
    let lines = u32::try_from(newlines + usize::from(last_unterminated)).unwrap_or(u32::MAX);
    Some((lines, 0))
}
