//! Seam A: a Place in-process, on real folders and real git repositories in the temp folder.

use yap_core::{Change, Place, PlaceError, PlaceFile};

mod common;

use common::Folder;

fn file(path: &str, change: Option<Change>) -> PlaceFile {
    PlaceFile { path: path.to_owned(), change }
}

#[test]
fn a_folder_inside_a_repository_is_found_at_the_repositorys_top() {
    let repo = Folder::repo(&[("src/main.rs", "fn main() {}\n")]);

    let place = Place::find(&repo.path().join("src")).unwrap();

    assert_eq!(place.root(), repo.path());
}

#[test]
fn a_folder_outside_git_is_found_as_it_is() {
    let folder = Folder::new();
    std::fs::create_dir(folder.path().join("sub")).unwrap();

    let place = Place::find(&folder.path().join("sub")).unwrap();

    assert_eq!(place.root(), folder.path().join("sub"));
}

#[test]
fn a_missing_folder_is_no_place() {
    let folder = Folder::new();

    let result = Place::find(&folder.path().join("missing"));

    assert!(matches!(result, Err(PlaceError::NotAFolder(_))), "got {result:?}");
}

#[test]
fn the_files_of_a_repository_carry_their_changes_and_leave_out_ignored_ones() {
    let repo = Folder::repo(&[
        (".gitignore", "build/\n"),
        ("kept.md", "same\n"),
        ("edited.md", "before\n"),
        ("removed.md", "gone soon\n"),
    ]);
    repo.write("edited.md", "after\n");
    std::fs::remove_file(repo.path().join("removed.md")).unwrap();
    repo.write("new/added.rs", "// new\n");
    repo.write("build/output.bin", "ignored\n");

    let files = Place::find(repo.path()).unwrap().files().unwrap();

    assert_eq!(
        files,
        vec![
            file(".gitignore", None),
            file("edited.md", Some(Change::Modified)),
            file("kept.md", None),
            file("new/added.rs", Some(Change::Added)),
            file("removed.md", Some(Change::Deleted)),
        ]
    );
}

#[test]
fn the_files_of_a_folder_outside_git_leave_out_hidden_folders_and_dependencies() {
    let folder = Folder::new();
    folder.write("notes.md", "notes\n");
    folder.write("docs/a.md", "a\n");
    folder.write(".cache/x", "x\n");
    folder.write("node_modules/pkg/index.js", "js\n");
    folder.write("target/debug/yap", "bin\n");

    let files = Place::find(folder.path()).unwrap().files().unwrap();

    assert_eq!(files, vec![file("docs/a.md", None), file("notes.md", None)]);
}

#[test]
fn the_change_of_one_file_is_reported() {
    let repo = Folder::repo(&[("a.md", "a\n"), ("b.md", "b\n")]);
    repo.write("a.md", "changed\n");
    let place = Place::find(repo.path()).unwrap();

    let changes = (place.change("a.md").unwrap(), place.change("b.md").unwrap());

    assert_eq!(changes, (Some(Change::Modified), None));
}

#[test]
fn reading_a_file_gives_its_bytes() {
    let repo = Folder::repo(&[("docs/readme.md", "# Hello\n")]);

    let bytes = Place::find(repo.path()).unwrap().read("docs/readme.md").unwrap();

    assert_eq!(bytes, b"# Hello\n");
}

#[test]
fn reading_outside_the_place_through_dot_dot_is_refused() {
    let repo = Folder::repo(&[("a.md", "a\n")]);

    let result = Place::find(repo.path()).unwrap().read("../secret");

    assert!(matches!(result, Err(PlaceError::Outside(_))), "got {result:?}");
}

#[test]
fn reading_an_absolute_path_is_refused() {
    let repo = Folder::repo(&[("a.md", "a\n")]);

    let result = Place::find(repo.path()).unwrap().read("/etc/hosts");

    assert!(matches!(result, Err(PlaceError::Outside(_))), "got {result:?}");
}

#[test]
fn reading_through_a_link_that_leads_out_of_the_place_is_refused() {
    let outside = Folder::new();
    outside.write("secret.txt", "secret\n");
    let repo = Folder::repo(&[("a.md", "a\n")]);
    std::os::unix::fs::symlink(outside.path().join("secret.txt"), repo.path().join("link.txt")).unwrap();

    let result = Place::find(repo.path()).unwrap().read("link.txt");

    assert!(matches!(result, Err(PlaceError::Outside(_))), "got {result:?}");
}

#[test]
fn the_original_is_the_file_as_last_committed() {
    let repo = Folder::repo(&[("a.md", "committed\n")]);
    repo.write("a.md", "edited\n");

    let original = Place::find(repo.path()).unwrap().original("a.md").unwrap();

    assert_eq!(original.as_deref(), Some(&b"committed\n"[..]));
}

#[test]
fn a_file_that_was_never_committed_has_no_original() {
    let repo = Folder::repo(&[("a.md", "a\n")]);
    repo.write("new.md", "new\n");

    let original = Place::find(repo.path()).unwrap().original("new.md").unwrap();

    assert_eq!(original, None);
}
