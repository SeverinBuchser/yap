//! Seam A: find in the Workspace, in-process, in real folders and git repositories in the temp
//! folder.

mod common;

use common::Folder;
use yap_core::{FindError, FindQuery, Found, MAX_MATCHES, Workspace};

/// What's found in `folder`.
fn find(folder: &Folder, query: FindQuery) -> Found {
    Workspace::of_folder(folder.path()).unwrap().find(&query, || false).unwrap()
}

fn text(text: &str) -> FindQuery {
    FindQuery { text: text.into(), ..FindQuery::default() }
}

fn regex(pattern: &str) -> FindQuery {
    FindQuery { regex: true, ..text(pattern) }
}

/// The matches, as `path:line:text`.
fn lines(found: &Found) -> Vec<String> {
    let of = |f: &yap_core::FoundFile| f.matches.iter().map(|m| format!("{}:{}:{}", f.path, m.line, m.text)).collect();
    found.files.iter().flat_map(|f| -> Vec<String> { of(f) }).collect()
}

#[test]
fn text_is_found_in_every_file_with_its_line() {
    let folder = Folder::new();
    folder.write("a.txt", "one\ntwo one\n");
    folder.write("sub/b.txt", "One one\r\n");

    let found = find(&folder, text("one"));

    assert_eq!(lines(&found), ["a.txt:1:one", "a.txt:2:one", "sub/b.txt:1:One", "sub/b.txt:1:one"]);
    assert!(!found.more);
}

#[test]
fn case_counts_when_asked_to() {
    let folder = Folder::new();
    folder.write("a.txt", "One one");

    let found = find(&folder, FindQuery { match_case: true, ..text("One") });

    assert_eq!(lines(&found), ["a.txt:1:One"]);
}

#[test]
fn a_regex_is_one_only_when_asked_to_be() {
    let folder = Folder::new();
    folder.write("a.txt", "a.c abc\r\nabc\r\n");

    assert_eq!(lines(&find(&folder, text("a.c"))), ["a.txt:1:a.c"]);
    assert_eq!(lines(&find(&folder, regex("^a.c$"))), ["a.txt:2:abc"]);
}

#[test]
fn a_regex_that_matches_nothing_at_all_finds_nothing() {
    let folder = Folder::new();
    folder.write("a.txt", "abc");

    assert_eq!(find(&folder, regex("x*")), Found::default());
}

#[test]
fn an_invalid_regex_is_refused() {
    let folder = Folder::new();

    let result = Workspace::of_folder(folder.path()).unwrap().find(&regex("("), || false);

    assert!(matches!(result, Err(FindError::Regex)), "{result:?}");
}

#[test]
fn a_match_says_where_it_is_in_its_line_as_the_page_counts() {
    let folder = Folder::new();
    folder.write("a.txt", "  é😀 here it is");

    let found = find(&folder, text("here"));

    let m = &found.files[0].matches[0];
    assert_eq!((m.start, m.end), (6, 10));
    assert_eq!((m.before.as_str(), m.after.as_str()), ("é😀 ", " it is"));
}

#[test]
fn a_long_line_is_cut_around_the_match() {
    let folder = Folder::new();
    folder.write("a.txt", &format!("{}here{}", "é".repeat(5000), "y".repeat(5000)));

    let found = find(&folder, text("here"));

    let m = &found.files[0].matches[0];
    assert_eq!((m.start, m.before.chars().count()), (5000, 61));
    assert!(m.before.starts_with('…') && m.after.len() < 300, "{m:?}");
}

#[test]
fn files_git_ignores_and_binary_files_are_skipped() {
    let repo = Folder::repo(&[("README", "")]);
    repo.write(".gitignore", "ignored.txt\n");
    repo.write("ignored.txt", "here");
    repo.write("picture.png", "\0here");
    repo.write("drawing.svg", "here");

    assert_eq!(lines(&find(&repo, text("here"))), ["drawing.svg:1:here"]);
}

#[test]
fn changed_files_come_first_and_worktrees_last() {
    let repo = Folder::repo(&[("README", "")]);
    repo.write("a.txt", "here");
    repo.write("b.txt", "here");
    repo.commit("files");
    let trees = Folder::new();
    let tree = trees.path().join("tree");
    repo.git(&["worktree", "add", "-q", "-b", "tree", tree.to_str().unwrap()]);
    std::fs::write(tree.join("a.txt"), "here, changed").unwrap();
    repo.write("b.txt", "here, changed");

    let found = find(&repo, text("here"));

    let from: Vec<_> = found.files.iter().map(|f| (f.root == repo.path(), f.path.as_str())).collect();
    assert_eq!(from, [(true, "b.txt"), (true, "a.txt"), (false, "a.txt"), (false, "b.txt")]);
}

#[test]
fn it_looks_only_in_the_places_picked() {
    let repo = Folder::repo(&[("README", "")]);
    repo.write("a.txt", "here");

    let nowhere = FindQuery { roots: Some(vec!["/elsewhere".into()]), ..text("here") };
    let there = FindQuery { roots: Some(vec![repo.path().into()]), ..text("here") };

    assert_eq!((find(&repo, nowhere).files.len(), find(&repo, there).files.len()), (0, 1));
}

#[test]
fn it_stops_at_the_most_matches_and_says_so() {
    let folder = Folder::new();
    folder.write("a.txt", &"x\n".repeat(MAX_MATCHES - 1));
    folder.write("b.txt", "x\nx\n");

    let found = find(&folder, text("x"));

    assert_eq!((lines(&found).len(), found.more), (MAX_MATCHES, true));
}

#[test]
fn exactly_the_most_matches_are_all_of_them() {
    let folder = Folder::new();
    folder.write("a.txt", &"x\n".repeat(MAX_MATCHES));

    let found = find(&folder, text("x"));

    assert_eq!((lines(&found).len(), found.more), (MAX_MATCHES, false));
}

#[test]
fn a_cancelled_find_gives_up() {
    let folder = Folder::new();
    folder.write("a.txt", "here");

    let found = Workspace::of_folder(folder.path()).unwrap().find(&text("here"), || true).unwrap();

    assert_eq!(found, Found::default());
}
