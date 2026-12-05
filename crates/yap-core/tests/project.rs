//! Seam A: a Project in-process, on real folders and real git repositories in the temp folder.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use yap_core::{Change, Project, ProjectError, ProjectFile};

/// A fresh folder in the temp folder, removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("yap-project-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path.canonicalize().unwrap())
    }

    /// A folder that's a git repository with `files` committed.
    fn repo(files: &[(&str, &str)]) -> Self {
        let folder = Self::new();
        folder.git(&["init", "-q"]);
        for (path, content) in files {
            folder.write(path, content);
        }
        folder.git(&["add", "-A"]);
        folder.git(&[
            "-c",
            "user.name=yap",
            "-c",
            "user.email=yap@example.com",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "first",
        ]);
        folder
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn write(&self, path: &str, content: &str) {
        let full = self.0.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, content).unwrap();
    }

    fn git(&self, args: &[&str]) {
        let status = Command::new("git").arg("-C").arg(&self.0).args(args).status().unwrap();
        assert!(status.success(), "git {args:?} failed");
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn file(path: &str, change: Option<Change>) -> ProjectFile {
    ProjectFile { path: path.to_owned(), change }
}

#[test]
fn a_folder_inside_a_repository_belongs_to_the_repositorys_project() {
    let repo = Folder::repo(&[("src/main.rs", "fn main() {}\n")]);

    let project = Project::find(&repo.path().join("src")).unwrap();

    assert_eq!(project.root(), repo.path());
}

#[test]
fn a_folder_outside_git_is_its_own_project() {
    let folder = Folder::new();
    std::fs::create_dir(folder.path().join("sub")).unwrap();

    let project = Project::find(&folder.path().join("sub")).unwrap();

    assert_eq!(project.root(), folder.path().join("sub"));
}

#[test]
fn a_missing_folder_is_no_project() {
    let folder = Folder::new();

    let result = Project::find(&folder.path().join("missing"));

    assert!(matches!(result, Err(ProjectError::NotAFolder(_))), "got {result:?}");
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

    let files = Project::find(repo.path()).unwrap().files().unwrap();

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

    let files = Project::find(folder.path()).unwrap().files().unwrap();

    assert_eq!(files, vec![file("docs/a.md", None), file("notes.md", None)]);
}

#[test]
fn the_change_of_one_file_is_reported() {
    let repo = Folder::repo(&[("a.md", "a\n"), ("b.md", "b\n")]);
    repo.write("a.md", "changed\n");
    let project = Project::find(repo.path()).unwrap();

    let changes = (project.change("a.md").unwrap(), project.change("b.md").unwrap());

    assert_eq!(changes, (Some(Change::Modified), None));
}

#[test]
fn reading_a_file_gives_its_bytes() {
    let repo = Folder::repo(&[("docs/readme.md", "# Hello\n")]);

    let bytes = Project::find(repo.path()).unwrap().read("docs/readme.md").unwrap();

    assert_eq!(bytes, b"# Hello\n");
}

#[test]
fn reading_outside_the_project_through_dot_dot_is_refused() {
    let repo = Folder::repo(&[("a.md", "a\n")]);

    let result = Project::find(repo.path()).unwrap().read("../secret");

    assert!(matches!(result, Err(ProjectError::Outside(_))), "got {result:?}");
}

#[test]
fn reading_an_absolute_path_is_refused() {
    let repo = Folder::repo(&[("a.md", "a\n")]);

    let result = Project::find(repo.path()).unwrap().read("/etc/hosts");

    assert!(matches!(result, Err(ProjectError::Outside(_))), "got {result:?}");
}

#[test]
fn reading_through_a_link_that_leads_out_of_the_project_is_refused() {
    let outside = Folder::new();
    outside.write("secret.txt", "secret\n");
    let repo = Folder::repo(&[("a.md", "a\n")]);
    std::os::unix::fs::symlink(outside.path().join("secret.txt"), repo.path().join("link.txt")).unwrap();

    let result = Project::find(repo.path()).unwrap().read("link.txt");

    assert!(matches!(result, Err(ProjectError::Outside(_))), "got {result:?}");
}

#[test]
fn the_original_is_the_file_as_last_committed() {
    let repo = Folder::repo(&[("a.md", "committed\n")]);
    repo.write("a.md", "edited\n");

    let original = Project::find(repo.path()).unwrap().original("a.md").unwrap();

    assert_eq!(original.as_deref(), Some(&b"committed\n"[..]));
}

#[test]
fn a_file_that_was_never_committed_has_no_original() {
    let repo = Folder::repo(&[("a.md", "a\n")]);
    repo.write("new.md", "new\n");

    let original = Project::find(repo.path()).unwrap().original("new.md").unwrap();

    assert_eq!(original, None);
}

#[test]
fn a_path_printed_relative_to_the_working_directory_is_located() {
    let repo = Folder::repo(&[("crates/core/src/lib.rs", "//\n")]);
    let project = Project::find(repo.path()).unwrap();

    let located = project.locate("src/lib.rs", &repo.path().join("crates/core"));

    assert_eq!(located.as_deref(), Some("crates/core/src/lib.rs"));
}

#[test]
fn a_path_printed_relative_to_the_root_is_located_from_a_subfolder() {
    let repo = Folder::repo(&[("docs/a.md", "a\n"), ("src/x.rs", "//\n")]);
    let project = Project::find(repo.path()).unwrap();

    let located = project.locate("./docs/a.md", &repo.path().join("src"));

    assert_eq!(located.as_deref(), Some("docs/a.md"));
}

#[test]
fn an_absolute_path_inside_the_project_is_located() {
    let repo = Folder::repo(&[("docs/a.md", "a\n")]);
    let project = Project::find(repo.path()).unwrap();

    let located = project.locate(repo.path().join("docs/a.md").to_str().unwrap(), repo.path());

    assert_eq!(located.as_deref(), Some("docs/a.md"));
}

#[test]
fn folders_missing_files_and_files_outside_the_project_are_not_located() {
    let outside = Folder::new();
    outside.write("elsewhere.md", "x\n");
    let repo = Folder::repo(&[("docs/a.md", "a\n")]);
    let project = Project::find(repo.path()).unwrap();
    let outside_file = outside.path().join("elsewhere.md");

    let located = ["docs", "missing.md", outside_file.to_str().unwrap()].map(|p| project.locate(p, repo.path()));

    assert_eq!(located, [None, None, None]);
}
