//! Seam A: files outside the Workspace (#24, ADR 0012): what a Card can show of them, and what
//! the Workspace says of a path that isn't in it.

mod common;

use std::path::Path;

use common::Folder;
use yap_core::{FileAt, OutsideError, Workspace, check_outside, read_outside};

#[test]
fn any_readable_file_is_read() {
    let elsewhere = Folder::new();
    elsewhere.write("plan.md", "# plan\n");

    let bytes = read_outside(&elsewhere.path().join("plan.md")).unwrap();

    assert_eq!(bytes, b"# plan\n");
}

#[test]
fn a_link_is_resolved_when_checked() {
    let elsewhere = Folder::new();
    elsewhere.write("plan.md", "x");
    std::os::unix::fs::symlink(elsewhere.path().join("plan.md"), elsewhere.path().join("link.md")).unwrap();

    let resolved = check_outside(&elsewhere.path().join("link.md")).unwrap();

    assert_eq!(resolved, elsewhere.path().join("plan.md"));
}

#[test]
fn a_folder_is_refused_naming_the_right_command() {
    let elsewhere = Folder::new();

    let result = check_outside(elsewhere.path());

    let Err(error @ OutsideError::Folder(_)) = result else { panic!("{result:?}") };
    assert!(error.to_string().contains("open it as the Workspace with `yap "), "{error}");
}

#[test]
fn a_missing_file_is_refused() {
    let elsewhere = Folder::new();

    let result = check_outside(&elsewhere.path().join("gone.md"));

    assert!(matches!(result, Err(OutsideError::Missing(_))), "{result:?}");
}

#[test]
fn a_device_is_refused() {
    let result = check_outside(Path::new("/dev/null"));

    assert!(matches!(result, Err(OutsideError::NotAFile(_))), "{result:?}");
}

#[test]
fn a_pipe_is_refused() {
    let elsewhere = Folder::new();
    let pipe = elsewhere.path().join("pipe");
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());

    let result = check_outside(&pipe);

    assert!(matches!(result, Err(OutsideError::NotAFile(_))), "{result:?}");
}

#[test]
fn a_file_that_cant_be_read_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let elsewhere = Folder::new();
    elsewhere.write("secret.txt", "x");
    let file = elsewhere.path().join("secret.txt");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
    // Root reads anything, which says nothing about yap.
    if std::fs::File::open(&file).is_ok() {
        return;
    }

    let result = check_outside(&file);

    assert!(matches!(result, Err(OutsideError::Read { .. })), "{result:?}");
}

#[test]
fn a_huge_file_is_too_large_to_read() {
    let elsewhere = Folder::new();
    let file = std::fs::File::create(elsewhere.path().join("big.log")).unwrap();
    file.set_len(9 * 1024 * 1024).unwrap();

    let result = read_outside(&elsewhere.path().join("big.log"));

    assert!(matches!(result, Err(OutsideError::TooLarge { .. })), "{result:?}");
}

#[test]
fn a_file_that_went_away_says_so() {
    let elsewhere = Folder::new();

    let result = read_outside(&elsewhere.path().join("gone.md"));

    let Err(error @ OutsideError::Gone(_)) = result else { panic!("{result:?}") };
    assert!(error.to_string().contains("gone"), "{error}");
}

#[test]
fn a_file_the_workspace_holds_is_inside_and_any_other_is_outside() {
    let repo = Folder::repo(&[("src/lib.rs", "x")]);
    let elsewhere = Folder::new();
    elsewhere.write("notes.md", "x");
    let workspace = Workspace::of_folder(repo.path()).unwrap();

    let inside = workspace.file_at(&repo.path().join("src/lib.rs")).unwrap();
    let outside = workspace.file_at(&elsewhere.path().join("notes.md")).unwrap();

    assert!(matches!(inside, FileAt::Inside { ref path, .. } if path == "src/lib.rs"));
    assert_eq!(outside, FileAt::Outside(elsewhere.path().join("notes.md")));
}

#[test]
fn a_workspace_without_folders_holds_nothing_and_lists_nothing() {
    let home = Folder::new();
    home.write("a.txt", "x");
    let workspace = Workspace::without_folders(home.path());

    assert_eq!(workspace.root(), home.path());
    assert!(workspace.files().is_empty());
    assert!(workspace.history_place().is_none());
    assert!(matches!(workspace.file_at(&home.path().join("a.txt")), Ok(FileAt::Outside(_))));
}

#[test]
fn a_path_printed_in_a_terminal_that_names_an_outside_file_is_located_with_no_root() {
    let repo = Folder::repo(&[("src/lib.rs", "x")]);
    let elsewhere = Folder::new();
    elsewhere.write("build.log", "x");
    elsewhere.write("sub/notes.md", "x");
    let workspace = Workspace::of_folder(repo.path()).unwrap();

    let absolute = workspace.locate(elsewhere.path().join("build.log").to_str().unwrap(), repo.path());
    let relative = workspace.locate("sub/notes.md", elsewhere.path());
    let folder = workspace.locate(elsewhere.path().to_str().unwrap(), repo.path());

    assert_eq!(
        absolute,
        Some((std::path::PathBuf::new(), elsewhere.path().join("build.log").to_string_lossy().into()))
    );
    assert_eq!(
        relative,
        Some((std::path::PathBuf::new(), elsewhere.path().join("sub/notes.md").to_string_lossy().into()))
    );
    assert_eq!(folder, None);
}

/// Takes away every right to the file at `path`; nothing is done when the tests run as root, which
/// reads anything.
fn unreadable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
    std::fs::File::open(path).is_err()
}

#[test]
fn a_path_printed_in_a_terminal_that_names_a_file_yap_cant_read_is_not_located() {
    let repo = Folder::repo(&[("src/lib.rs", "x")]);
    let elsewhere = Folder::new();
    elsewhere.write("secret.log", "x");
    repo.write("src/locked.rs", "x");
    let workspace = Workspace::of_folder(repo.path()).unwrap();
    if !(unreadable(&elsewhere.path().join("secret.log")) && unreadable(&repo.path().join("src/locked.rs"))) {
        return;
    }

    let outside = workspace.locate(elsewhere.path().join("secret.log").to_str().unwrap(), repo.path());
    let inside = workspace.locate("src/locked.rs", repo.path());

    assert_eq!((outside, inside), (None, None));
}

#[test]
fn a_path_that_is_not_absolute_is_refused_as_an_outside_file() {
    let result = check_outside(Path::new("notes.md"));
    let read = read_outside(Path::new("notes.md"));

    assert!(matches!(result, Err(OutsideError::NotAbsolute(_))), "{result:?}");
    assert!(matches!(read, Err(OutsideError::NotAbsolute(_))), "{read:?}");
}

#[test]
fn a_relative_path_is_not_looked_up_in_the_workspace_either() {
    let repo = Folder::repo(&[("src/lib.rs", "x")]);
    let workspace = Workspace::of_folder(repo.path()).unwrap();

    let result = workspace.file_at(Path::new("src/lib.rs"));

    assert!(matches!(result, Err(OutsideError::NotAbsolute(_))), "{result:?}");
}
