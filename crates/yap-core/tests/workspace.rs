//! Seam A: a Workspace in-process (its Folders, submodules and Worktrees, what their files are
//! called, and where a path leads), on real folders and git repositories in the temp folder.

use std::path::Path;

use yap_core::{Change, Folder as Listed, PlaceError, Workspace, reference_path};

mod common;

use common::Folder;

fn workspace(folders: &[&Path]) -> Workspace {
    Workspace::new(folders.iter().map(Listed::new).collect()).unwrap()
}

/// Every file as `path [badge]…`, in the order the Workspace lists them.
fn names(workspace: &Workspace) -> Vec<String> {
    let files = workspace.files();
    let places = workspace.places();
    let badges = |root: &Path| places.members().iter().find(|m| m.place.root() == root).unwrap().badges.clone();
    files.iter().map(|f| badges(&f.root).iter().fold(f.path.clone(), |name, b| format!("{name} [{b}]"))).collect()
}

/// Makes a Worktree of `repo` at `dir`, on a new branch.
fn add_worktree(repo: &Folder, dir: &Path) {
    let branch = format!("b-{}", dir.file_name().unwrap().to_string_lossy());
    repo.git(&["worktree", "add", "-q", "-b", &branch, dir.to_str().unwrap()]);
}

/// Checks `sub` out in `repo` as the submodule `path`, and commits it.
fn add_submodule(repo: &Folder, sub: &Folder, path: &str) {
    let from = sub.path().to_str().unwrap();
    repo.git(&["-c", "protocol.file.allow=always", "submodule", "--quiet", "add", from, path]);
    repo.commit("add a submodule");
}

#[test]
fn a_folder_inside_a_repository_is_widened_to_it() {
    let repo = Folder::repo(&[("src/main.rs", "fn main() {}\n")]);

    let workspace = Workspace::of_folder(&repo.path().join("src")).unwrap();

    assert_eq!(workspace.root(), repo.path());
}

#[test]
fn a_missing_folder_is_no_workspace() {
    let folder = Folder::new();

    let result = Workspace::of_folder(&folder.path().join("missing")).map(|_| ());

    assert!(matches!(result, Err(PlaceError::NotAFolder(_))), "got {result:?}");
}

#[test]
fn files_of_every_folder_but_the_root_carry_a_badge() {
    let home = Folder::new();
    home.write("a/file.txt", "a");
    home.write("c/file.txt", "c");

    let workspace = workspace(&[&home.path().join("a"), &home.path().join("c")]);

    assert_eq!(names(&workspace), ["file.txt", "file.txt [c]"]);
}

#[test]
fn a_folders_badge_is_the_name_it_was_given() {
    let home = Folder::new();
    home.write("a/x", "");
    home.write("c/file.txt", "c");
    let c = Listed { path: home.path().join("c"), name: Some("Deployment".into()) };

    let workspace = Workspace::new(vec![Listed::new(home.path().join("a")), c]).unwrap();

    assert_eq!(names(&workspace), ["x", "file.txt [Deployment]"]);
}

#[test]
fn a_file_in_nested_folders_belongs_to_the_innermost_and_is_listed_once() {
    let repo = Folder::repo(&[("web/a.txt", ""), ("web/frontend/b.txt", ""), ("other.txt", "")]);

    let workspace = workspace(&[&repo.path().join("web"), &repo.path().join("web/frontend")]);

    assert_eq!(names(&workspace), ["a.txt", "b.txt [frontend]"]);
}

#[test]
fn a_folder_below_its_repositorys_top_has_only_its_own_files_changes_and_history() {
    let repo = Folder::repo(&[("web/a.txt", "one\n"), ("api/b.txt", "one\n")]);
    repo.write("api/b.txt", "two\n");
    repo.commit("change the api");
    repo.write("web/a.txt", "two\n");
    repo.write("api/b.txt", "three\n");
    let place = workspace(&[&repo.path().join("web")]).places().members()[0].place.clone();

    let changed: Vec<_> = place.uncommitted().unwrap().into_iter().map(|f| (f.path, f.change, f.lines)).collect();
    let log = place.log(None).unwrap();

    assert_eq!(changed, [("a.txt".to_owned(), Change::Modified, Some((1, 1)))]);
    assert_eq!(place.change("a.txt").unwrap(), Some(Change::Modified));
    assert_eq!(place.original("a.txt").unwrap().as_deref(), Some(&b"one\n"[..]));
    assert_eq!(log.iter().map(|c| c.subject.as_str()).collect::<Vec<_>>(), ["first"]);
    assert_eq!(
        place.commit_files(&log[0].hash).unwrap().iter().map(|f| f.path.as_str()).collect::<Vec<_>>(),
        ["a.txt"]
    );
    assert_eq!(place.read_at(&log[0].hash, "a.txt").unwrap().as_deref(), Some(&b"one\n"[..]));
}

#[test]
fn a_checked_out_submodule_is_covered_with_its_own_changes() {
    let sub = Folder::repo(&[("lib.rs", "one\n")]);
    let repo = Folder::repo(&[("file.txt", "a\n")]);
    add_submodule(&repo, &sub, "b");
    repo.write("b/lib.rs", "two\n");

    let workspace = workspace(&[repo.path()]);

    assert_eq!(names(&workspace), [".gitmodules", "file.txt", "lib.rs [b]"]);
    let lib = workspace.files().into_iter().find(|f| f.path == "lib.rs").unwrap();
    assert_eq!((lib.root, lib.change), (repo.path().join("b"), Some(Change::Modified)));
}

#[test]
fn the_worktrees_of_a_folder_are_listed_after_the_main_checkouts() {
    let elsewhere = Folder::new();
    let a = Folder::repo(&[("file.txt", "a\n")]);
    let home = Folder::new();
    home.write("c/c.txt", "");
    add_worktree(&a, &elsewhere.path().join("fix-login"));

    let workspace = workspace(&[a.path(), &home.path().join("c")]);

    assert_eq!(names(&workspace), ["file.txt", "c.txt [c]", "file.txt [fix-login]"]);
}

#[test]
fn a_worktree_of_another_folder_carries_both_badges() {
    let home = Folder::new();
    home.write("a/a.txt", "");
    let c = Folder::repo(&[("file.txt", "c\n")]);
    add_worktree(&c, &home.path().join("fix-login"));

    let listed = Listed { path: c.path().to_path_buf(), name: Some("c".into()) };
    let workspace = Workspace::new(vec![Listed::new(home.path().join("a")), listed]).unwrap();

    assert_eq!(names(&workspace), ["a.txt", "file.txt [c]", "file.txt [c] [fix-login]"]);
}

#[test]
fn a_worktree_of_a_subfolder_brings_in_that_subfolder() {
    let elsewhere = Folder::new();
    let repo = Folder::repo(&[("web/a.txt", ""), ("api/b.txt", "")]);
    add_worktree(&repo, &elsewhere.path().join("fix"));

    let workspace = workspace(&[&repo.path().join("web")]);

    assert_eq!(names(&workspace), ["a.txt", "a.txt [fix]"]);
}

#[test]
fn a_worktree_inside_its_own_repository_is_listed_once() {
    let repo = Folder::repo(&[("a.txt", "")]);
    add_worktree(&repo, &repo.path().join("trees/fix"));

    let workspace = workspace(&[repo.path()]);

    assert_eq!(names(&workspace), ["a.txt", "a.txt [fix]"]);
}

#[test]
fn a_workspace_opened_in_a_worktree_shows_only_that_worktree() {
    let elsewhere = Folder::new();
    let repo = Folder::repo(&[("a.txt", "")]);
    add_worktree(&repo, &elsewhere.path().join("fix"));

    let workspace = Workspace::of_folder(&elsewhere.path().join("fix")).unwrap();

    assert_eq!(names(&workspace), ["a.txt"]);
}

#[test]
fn a_worktree_joins_when_its_made_and_leaves_when_its_removed() {
    let elsewhere = Folder::new();
    let dir = elsewhere.path().join("fix");
    let repo = Folder::repo(&[("a.txt", "")]);
    let workspace = workspace(&[repo.path()]);
    assert_eq!(names(&workspace), ["a.txt"]);

    add_worktree(&repo, &dir);
    assert_eq!(names(&workspace), ["a.txt", "a.txt [fix]"]);

    repo.git(&["worktree", "remove", dir.to_str().unwrap()]);
    assert_eq!(names(&workspace), ["a.txt"]);
    let result = workspace.place(&dir);
    assert!(matches!(result, Err(PlaceError::Gone(_))), "{result:?}");
}

#[test]
fn places_with_the_same_name_show_enough_of_their_path() {
    let home = Folder::new();
    for dir in ["root", "one/app", "two/app"] {
        home.write(&format!("{dir}/x"), "");
    }

    let workspace =
        workspace(&["root", "one/app", "two/app"].map(|d| home.path().join(d)).each_ref().map(|p| p.as_path()));

    assert_eq!(names(&workspace), ["x", "x [one/app]", "x [two/app]"]);
}

#[test]
fn a_folder_that_doesnt_exist_joins_once_it_appears() {
    let home = Folder::new();
    home.write("a/x", "");
    let workspace = workspace(&[&home.path().join("a"), &home.path().join("later")]);
    assert_eq!(names(&workspace), ["x"]);

    home.write("later/y", "");

    assert_eq!(names(&workspace), ["x", "y [later]"]);
}

#[test]
fn a_search_narrows_to_a_folder_with_its_submodules_but_not_its_worktrees() {
    let elsewhere = Folder::new();
    let sub = Folder::repo(&[("lib.rs", "")]);
    let repo = Folder::repo(&[("a.txt", "")]);
    add_submodule(&repo, &sub, "b");
    add_worktree(&repo, &elsewhere.path().join("fix"));

    let scopes = workspace(&[repo.path()]).places().scopes();

    let (root, b, fix) = (repo.path().to_path_buf(), repo.path().join("b"), elsewhere.path().join("fix"));
    let root_name = root.file_name().unwrap().to_str().unwrap().to_owned();
    let scopes: Vec<_> = scopes.into_iter().map(|s| (s.name, s.roots)).collect();
    assert_eq!(scopes, [(root_name, vec![root, b.clone()]), ("b".into(), vec![b]), ("fix".into(), vec![fix])]);
}

#[test]
fn a_place_the_workspace_doesnt_hold_is_refused() {
    let folder = Folder::new();

    let result = workspace(&[folder.path()]).place(Path::new("/etc"));

    assert!(matches!(result, Err(PlaceError::Gone(_))), "{result:?}");
}

#[test]
fn a_path_printed_relative_to_the_working_directory_is_located() {
    let repo = Folder::repo(&[("crates/core/src/lib.rs", "//\n")]);

    let located = workspace(&[repo.path()]).locate("src/lib.rs", &repo.path().join("crates/core"));

    assert_eq!(located, Some((repo.path().to_path_buf(), "crates/core/src/lib.rs".into())));
}

#[test]
fn a_path_printed_relative_to_a_folder_is_located_from_elsewhere() {
    let a = Folder::repo(&[("a.md", "")]);
    let c = Folder::repo(&[("docs/c.md", "")]);

    let located = workspace(&[a.path(), c.path()]).locate("./docs/c.md", Path::new("/"));

    assert_eq!(located, Some((c.path().to_path_buf(), "docs/c.md".into())));
}

#[test]
fn folders_missing_files_and_files_outside_the_workspace_are_not_located() {
    let outside = Folder::new();
    outside.write("elsewhere.md", "x\n");
    let repo = Folder::repo(&[("docs/a.md", "a\n")]);
    let workspace = workspace(&[repo.path()]);
    let outside_file = outside.path().join("elsewhere.md");

    let located = ["docs", "missing.md", outside_file.to_str().unwrap()].map(|p| workspace.locate(p, repo.path()));

    assert_eq!(located, [None, None, None]);
}

#[test]
fn a_reference_is_relative_to_the_agents_working_directory_when_the_file_is_inside_it() {
    let path = reference_path(Path::new("/code/app/src/main.rs"), Some(Path::new("/code/app")));

    assert_eq!(path, "src/main.rs");
}

#[test]
fn a_reference_to_a_file_elsewhere_is_absolute() {
    let path = reference_path(Path::new("/code/lib/main.rs"), Some(Path::new("/code/app")));

    assert_eq!(path, "/code/lib/main.rs");
}

#[test]
fn a_worktree_named_like_the_root_is_told_apart_from_it() {
    let repo = Folder::repo(&[("x", "")]);
    let elsewhere = Folder::new();
    let tree = elsewhere.path().join(repo.path().file_name().unwrap());
    add_worktree(&repo, &tree);

    let scopes = workspace(&[repo.path()]).places().scopes();

    let root = repo.path().iter().rev().take(2).map(|p| p.to_str().unwrap()).collect::<Vec<_>>();
    assert_eq!(scopes[0].name, format!("{}/{}", root[1], root[0]));
    assert_eq!(scopes[1].name, root[0]);
}
