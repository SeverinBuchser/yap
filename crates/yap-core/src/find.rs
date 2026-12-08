//! Find in the Workspace (#21): text in its files, as they are on disk.

use std::path::PathBuf;

use regex::{Regex, RegexBuilder};

use crate::place::Change;
use crate::workspace::{ListedFile, Workspace};

/// The most matches it finds.
pub const MAX_MATCHES: usize = 2000;

/// How many files each thread reads before it's checked whether to go on.
const FILES_PER_THREAD: usize = 32;

/// How much of a long line is kept around a match: characters before it, and from its start on.
const KEPT: (usize, usize) = (60, 240);

/// What to look for.
#[derive(Debug, Clone, Default)]
pub struct FindQuery {
    pub text: String,
    pub match_case: bool,
    /// Whether `text` is a regex.
    pub regex: bool,
    /// The roots of the Places to look in; all of them when `None`.
    pub roots: Option<Vec<PathBuf>>,
}

/// Why nothing can be looked for.
#[derive(Debug, thiserror::Error)]
pub enum FindError {
    /// The regex isn't a valid one.
    #[error("that isn't a valid regex")]
    Regex,
}

/// What was found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// The files with matches: those of main checkouts first, then of Worktrees, changed ones first
    /// in each.
    pub files: Vec<FoundFile>,
    /// Whether there are more than `MAX_MATCHES`.
    pub more: bool,
}

/// A file with matches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundFile {
    pub root: PathBuf,
    pub path: String,
    pub change: Option<Change>,
    pub matches: Vec<FoundMatch>,
}

/// A match. Offsets in a line are in UTF-16 units, as the page counts them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundMatch {
    /// Its line, counted from 1.
    pub line: usize,
    /// Where it starts and ends in that line.
    pub start: usize,
    pub end: usize,
    /// The line: before the match, the match, and after it, cut when it's long.
    pub before: String,
    pub text: String,
    pub after: String,
}

impl Workspace {
    /// Looks for `query` in the Workspace's files. Gives up, with what it has, once `cancelled`.
    pub fn find(&self, query: &FindQuery, cancelled: impl Fn() -> bool) -> Result<Found, FindError> {
        if query.text.is_empty() {
            return Ok(Found::default());
        }
        let pattern = if query.regex { query.text.clone() } else { regex::escape(&query.text) };
        let regex = RegexBuilder::new(&pattern)
            .case_insensitive(!query.match_case)
            .multi_line(true)
            .crlf(true)
            .build()
            .map_err(|_| FindError::Regex)?;

        let mut files = self.files();
        files.retain(|f| query.roots.as_ref().is_none_or(|roots| roots.contains(&f.root)));
        let places = self.places();
        files.sort_by_key(|f| (places.at(&f.root).is_some_and(|m| m.worktree.is_some()), f.change.is_none()));

        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let mut found = Found::default();
        let mut left = MAX_MATCHES;
        for files in files.chunks(threads * FILES_PER_THREAD) {
            if cancelled() {
                break;
            }
            for mut file in find_in_all(self, files, &regex) {
                if left == 0 {
                    found.more = true;
                    return Ok(found);
                }
                found.more = file.matches.len() > left;
                file.matches.truncate(left);
                left -= file.matches.len();
                found.files.push(file);
                if found.more {
                    return Ok(found);
                }
            }
        }
        Ok(found)
    }
}

/// The matches in `files`, read on several threads, in their order.
fn find_in_all(workspace: &Workspace, files: &[ListedFile], regex: &Regex) -> Vec<FoundFile> {
    std::thread::scope(|scope| {
        let find = |files: &[ListedFile]| -> Vec<FoundFile> {
            files.iter().filter_map(|file| find_in(workspace, file, regex)).collect()
        };
        let finding: Vec<_> = files.chunks(FILES_PER_THREAD).map(|files| scope.spawn(move || find(files))).collect();
        finding.into_iter().flat_map(|thread| thread.join().unwrap_or_default()).collect()
    })
}

/// The matches in `file`; `None` without any, or when it isn't text that can be read (a deleted file,
/// a picture, one that's too large).
fn find_in(workspace: &Workspace, file: &ListedFile, regex: &Regex) -> Option<FoundFile> {
    let bytes = workspace.place(&file.root).ok()?.read(&file.path).ok()?;
    if bytes.contains(&0) {
        return None;
    }
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let mut matches = Vec::new();
    // Most files have none, which is quicker to see in the whole text.
    let lines = regex.is_match(text).then(|| text.lines()).into_iter().flatten();
    for (i, line) in lines.enumerate() {
        // One more than is shown says that there are more.
        let room = MAX_MATCHES + 1 - matches.len();
        let in_line = regex.find_iter(line).filter(|m| !m.is_empty()).take(room);
        matches.extend(in_line.map(|m| found_match(i + 1, line, m.range())));
    }
    let ListedFile { root, path, change } = file.clone();
    (!matches.is_empty()).then_some(FoundFile { root, path, change, matches })
}

fn found_match(number: usize, line: &str, at: std::ops::Range<usize>) -> FoundMatch {
    let (before, text, after) = (&line[..at.start], &line[at.clone()], &line[at.end..]);
    let start = before.encode_utf16().count();
    let kept_from = before.char_indices().rev().nth(KEPT.0).map(|(i, c)| i + c.len_utf8());
    let before = match kept_from {
        Some(from) => format!("…{}", &before[from..]),
        None => before.trim_start().to_owned(),
    };
    let shown: String = text.chars().take(KEPT.1).collect();
    let room = KEPT.1.saturating_sub(shown.chars().count());
    FoundMatch {
        line: number,
        start,
        end: start + text.encode_utf16().count(),
        before,
        text: shown,
        after: after.chars().take(room).collect(),
    }
}
