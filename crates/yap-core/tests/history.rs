//! Seam A: a Project's History in-process (commits, their files, the uncommitted Changes), on real
//! git repositories in the temp folder.

use yap_core::{Change, CommitFile, Project, ProjectError};

mod common;

use common::Folder;

fn project(folder: &Folder) -> Project {
    Project::find(folder.path()).unwrap()
}

#[test]
fn the_log_lists_commits_newest_first_with_their_messages() {
    let repo = Folder::repo(&[("a.txt", "one\n")]);
    repo.write("a.txt", "two\n");
    repo.commit("change a\n\nWhy it changed.");

    let log = project(&repo).log(None).unwrap();

    let subjects: Vec<&str> = log.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(subjects, ["change a", "first"]);
    assert_eq!(log[0].body, "Why it changed.");
    assert_eq!(log[0].author, "yap");
}

#[test]
fn only_the_first_commit_is_a_root() {
    let repo = Folder::repo(&[("a.txt", "one\n")]);
    repo.write("a.txt", "two\n");
    repo.commit("second");

    let log = project(&repo).log(None).unwrap();

    assert_eq!(log.iter().map(|c| c.root).collect::<Vec<_>>(), [false, true]);
}

#[test]
fn the_newest_commit_carries_the_branch_checked_out() {
    let repo = Folder::repo(&[("a.txt", "one\n")]);
    repo.git(&["branch", "-M", "trunk"]);

    let log = project(&repo).log(None).unwrap();

    assert_eq!(log[0].refs, ["HEAD -> trunk"]);
}

#[test]
fn the_log_of_one_file_lists_only_the_commits_that_changed_it() {
    let repo = Folder::repo(&[("a.txt", "one\n"), ("b.txt", "one\n")]);
    repo.write("b.txt", "two\n");
    repo.commit("change b");

    let log = project(&repo).log(Some("a.txt")).unwrap();

    assert_eq!(log.iter().map(|c| c.subject.as_str()).collect::<Vec<_>>(), ["first"]);
}

#[test]
fn a_repository_without_commits_has_an_empty_log() {
    let repo = Folder::new();
    repo.git(&["init", "-q"]);

    let log = project(&repo).log(None).unwrap();

    assert!(log.is_empty(), "a log appeared out of nothing: {log:?}");
}

#[test]
fn a_folder_outside_git_has_an_empty_log() {
    let folder = Folder::new();

    let log = project(&folder).log(None).unwrap();

    assert!(log.is_empty());
}

#[test]
fn a_commits_files_carry_their_change_and_lines() {
    let repo = Folder::repo(&[("keep.txt", "a\nb\n"), ("gone.txt", "x\n")]);
    repo.write("keep.txt", "a\nc\nd\n");
    repo.write("new.txt", "1\n2\n");
    std::fs::remove_file(repo.path().join("gone.txt")).unwrap();
    repo.commit("second");
    let project = project(&repo);
    let hash = project.log(None).unwrap()[0].hash.clone();

    let files = project.commit_files(&hash).unwrap();

    assert_eq!(
        files,
        [
            CommitFile { path: "gone.txt".into(), change: Change::Deleted, lines: Some((0, 1)) },
            CommitFile { path: "keep.txt".into(), change: Change::Modified, lines: Some((2, 1)) },
            CommitFile { path: "new.txt".into(), change: Change::Added, lines: Some((2, 0)) },
        ]
    );
}

#[test]
fn a_first_commit_added_every_file_it_holds() {
    let repo = Folder::repo(&[("a.txt", "one\n"), ("src/b.rs", "fn b() {}\n")]);
    let project = project(&repo);
    let hash = project.log(None).unwrap()[0].hash.clone();

    let files = project.commit_files(&hash).unwrap();

    assert!(files.iter().all(|f| f.change == Change::Added), "{files:?}");
    assert_eq!(files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["a.txt", "src/b.rs"]);
}

#[test]
fn a_binary_file_has_no_line_counts() {
    let repo = Folder::repo(&[("a.txt", "one\n")]);
    std::fs::write(repo.path().join("image.bin"), [0u8, 1, 2, 0, 255]).unwrap();
    repo.commit("add a binary");
    let project = project(&repo);
    let hash = project.log(None).unwrap()[0].hash.clone();

    let files = project.commit_files(&hash).unwrap();

    assert_eq!(files[0].lines, None);
}

#[test]
fn something_other_than_a_hash_is_refused_as_a_commit() {
    let repo = Folder::repo(&[("a.txt", "one\n")]);

    let result = project(&repo).commit_files("--output=/tmp/x");

    assert!(matches!(result, Err(ProjectError::NotACommit(_))), "{result:?}");
}

#[test]
fn the_uncommitted_changes_count_lines_of_tracked_and_new_files() {
    let repo = Folder::repo(&[("a.txt", "one\ntwo\n")]);
    repo.write("a.txt", "one\nthree\nfour\n");
    repo.write("new.txt", "x\ny\nz");

    let files = project(&repo).uncommitted().unwrap();

    assert_eq!(
        files,
        [
            CommitFile { path: "a.txt".into(), change: Change::Modified, lines: Some((2, 1)) },
            CommitFile { path: "new.txt".into(), change: Change::Added, lines: Some((3, 0)) },
        ]
    );
}

#[test]
fn a_clean_repository_has_no_uncommitted_changes() {
    let repo = Folder::repo(&[("a.txt", "one\n")]);

    let files = project(&repo).uncommitted().unwrap();

    assert!(files.is_empty(), "{files:?}");
}

#[test]
fn a_file_is_read_as_a_commit_left_it_and_as_it_was_before() {
    let repo = Folder::repo(&[("a.txt", "one\n")]);
    repo.write("a.txt", "two\n");
    repo.commit("second");
    let project = project(&repo);
    let hash = project.log(None).unwrap()[0].hash.clone();

    let at = project.read_at(&hash, "a.txt").unwrap();
    let before = project.read_before(&hash, "a.txt").unwrap();

    assert_eq!(at.as_deref(), Some(&b"two\n"[..]));
    assert_eq!(before.as_deref(), Some(&b"one\n"[..]));
}

#[test]
fn nothing_was_before_a_first_commit() {
    let repo = Folder::repo(&[("a.txt", "one\n")]);
    let project = project(&repo);
    let hash = project.log(None).unwrap()[0].hash.clone();

    let before = project.read_before(&hash, "a.txt").unwrap();

    assert_eq!(before, None);
}

#[test]
fn reading_a_commits_file_outside_the_project_is_refused() {
    let repo = Folder::repo(&[("a.txt", "one\n")]);
    let project = project(&repo);
    let hash = project.log(None).unwrap()[0].hash.clone();

    let result = project.read_at(&hash, "../a.txt");

    assert!(matches!(result, Err(ProjectError::Outside(_))), "{result:?}");
}

#[test]
fn the_branch_is_the_one_checked_out() {
    let repo = Folder::repo(&[("a.txt", "one\n")]);
    repo.git(&["checkout", "-qb", "feature"]);

    let branch = project(&repo).branch();

    assert_eq!(branch.as_deref(), Some("feature"));
}
