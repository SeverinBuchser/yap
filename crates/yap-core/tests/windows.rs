//! Seam A: the windows, one per Workspace, in-process in real folders: which one opens, which one a
//! command acts on, and which come back when yap starts again.

mod common;

use std::path::{Path, PathBuf};

use common::Folder;
use yap_core::{RouteError, Store, WindowId, Windows};

/// A fresh Windows over a store in `home`, as yap has it at each start.
fn windows(home: &Folder) -> Windows {
    Windows::new(None, Store::new(home.path().join("yap")))
}

fn workspace() -> Folder {
    Folder::repo(&[("src/lib.rs", "fn main() {}\n")])
}

fn identity(windows: &Windows, id: WindowId) -> PathBuf {
    windows.get(id).unwrap().identity()
}

#[test]
fn opening_a_workspace_again_brings_its_window_forward_instead_of_opening_another() {
    let (home, app) = (Folder::new(), workspace());
    let windows = windows(&home);
    let first = windows.open(app.path()).unwrap();

    let again = windows.open(&app.path().join("src")).unwrap();

    assert!(first.created && !again.created);
    assert_eq!(first.id, again.id);
    assert_eq!(windows.ids(), vec![first.id]);
}

#[test]
fn a_workspace_file_and_its_folder_are_two_workspaces_with_a_window_each() {
    let (home, app) = (Folder::new(), workspace());
    app.write("app.yap-workspace", r#"{ "folders": [{ "path": "src" }] }"#);
    let windows = windows(&home);

    let folder = windows.open(app.path()).unwrap();
    let file = windows.open(&app.path().join("app.yap-workspace")).unwrap();
    let file_again = windows.open(&app.path().join("app.yap-workspace")).unwrap();

    assert_ne!(folder.id, file.id);
    assert_eq!((file.id, file_again.created), (file_again.id, false));
}

#[test]
fn a_command_in_a_terminal_acts_on_that_terminals_window() {
    let (home, (a, b)) = (Folder::new(), (workspace(), workspace()));
    let windows = windows(&home);
    let in_a = windows.open(a.path()).unwrap().id;
    windows.open(b.path()).unwrap();

    // Even for a path another window holds: whether it is inside is for the command to say.
    let routed = windows.route(Some(in_a), Some(&b.path().join("src/lib.rs"))).unwrap();

    assert_eq!(routed.id, in_a);
}

#[test]
fn a_command_elsewhere_acts_on_the_window_whose_workspace_holds_its_path() {
    let (home, (a, b)) = (Folder::new(), (workspace(), workspace()));
    let windows = windows(&home);
    let in_a = windows.open(a.path()).unwrap().id;
    windows.open(b.path()).unwrap();

    let routed = windows.route(None, Some(&a.path().join("src/lib.rs"))).unwrap();

    assert_eq!(routed.id, in_a);
}

#[test]
fn a_path_two_windows_hold_goes_to_the_one_used_last() {
    let (home, a) = (Folder::new(), workspace());
    a.write("app.yap-workspace", r#"{ "folders": [{ "path": "src" }] }"#);
    let windows = windows(&home);
    let folder = windows.open(a.path()).unwrap().id;
    let file = windows.open(&a.path().join("app.yap-workspace")).unwrap().id;
    let path = a.path().join("src/lib.rs");

    let before = windows.route(None, Some(&path)).unwrap().id;
    windows.used(folder);
    let after = windows.route(None, Some(&path)).unwrap().id;

    assert_eq!((before, after), (file, folder));
}

#[test]
fn a_path_no_window_holds_fails() {
    let (home, (a, elsewhere)) = (Folder::new(), (workspace(), workspace()));
    let windows = windows(&home);
    windows.open(a.path()).unwrap();

    let result = windows.route(None, Some(&elsewhere.path().join("src/lib.rs")));

    assert!(matches!(result, Err(RouteError::NoneHolds(_))), "{:?}", result.err());
}

#[test]
fn a_command_without_a_path_acts_on_the_window_used_last() {
    let (home, (a, b)) = (Folder::new(), (workspace(), workspace()));
    let windows = windows(&home);
    let in_a = windows.open(a.path()).unwrap().id;
    let in_b = windows.open(b.path()).unwrap().id;

    let before = windows.route(None, None).unwrap().id;
    windows.used(in_a);
    let after = windows.route(None, None).unwrap().id;

    assert_eq!((before, after), (in_b, in_a));
}

#[test]
fn a_terminal_whose_window_is_gone_is_treated_as_a_command_elsewhere() {
    let (home, a) = (Folder::new(), workspace());
    let windows = windows(&home);
    let id = windows.open(a.path()).unwrap().id;

    let routed = windows.route(Some(WindowId(99)), None).unwrap();

    assert_eq!(routed.id, id);
}

#[test]
fn with_no_window_a_command_fails_saying_how_to_open_one() {
    let home = Folder::new();
    let windows = windows(&home);

    let result = windows.route(None, None);

    let Err(error) = result else { panic!("routed") };
    assert_eq!(error.to_string(), "No yap window is open: open a Workspace with `yap <folder>`.");
}

#[test]
fn a_closed_window_takes_no_more_commands() {
    let (home, (a, b)) = (Folder::new(), (workspace(), workspace()));
    let windows = windows(&home);
    let in_a = windows.open(a.path()).unwrap().id;
    let in_b = windows.open(b.path()).unwrap().id;

    windows.closed(in_b);

    assert_eq!(windows.route(None, None).unwrap().id, in_a);
    assert!(matches!(windows.route(None, Some(&b.path().join("src/lib.rs"))), Err(RouteError::NoneHolds(_))));
}

#[test]
fn every_window_open_at_quit_comes_back_the_one_used_last_first() {
    let (home, (a, b)) = (Folder::new(), (workspace(), workspace()));
    let before = windows(&home);
    before.open(a.path()).unwrap();
    before.open(b.path()).unwrap();
    before.quit();
    for id in before.ids() {
        before.closed(id);
    }

    let after = windows(&home);
    let restored = after.restore(None);

    assert_eq!(restored.len(), 2);
    assert!(restored.iter().all(|w| w.created));
    assert_eq!(identity(&after, after.ids()[0]), b.path().canonicalize().unwrap());
    assert_eq!(identity(&after, after.ids()[1]), a.path().canonicalize().unwrap());
}

#[test]
fn a_window_you_closed_doesnt_come_back_but_its_workspace_is_the_one_to_reopen() {
    let (home, (a, b)) = (Folder::new(), (workspace(), workspace()));
    let before = windows(&home);
    before.open(a.path()).unwrap();
    let in_b = before.open(b.path()).unwrap().id;
    before.closed(in_b);

    let after = windows(&home);
    let restored = after.restore(None);

    assert_eq!(restored.len(), 1);
    assert_eq!(identity(&after, restored[0].id), a.path().canonicalize().unwrap());
    let reopened = windows(&home).reopen(None).unwrap();
    assert_eq!(reopened.open.identity(), b.path().canonicalize().unwrap());
}

#[test]
fn with_no_window_open_at_quit_the_workspace_closed_last_opens_else_home() {
    let (home, a, user_home) = (Folder::new(), workspace(), workspace());
    let first = windows(&home);
    let none = first.restore(Some(user_home.path()));
    assert_eq!(none[0].open.identity(), user_home.path().canonicalize().unwrap());
    first.closed(none[0].id);
    let second = windows(&home);
    let id = second.open(a.path()).unwrap().id;
    second.closed(id);

    let restored = windows(&home).restore(Some(user_home.path()));

    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].open.identity(), a.path().canonicalize().unwrap());
}

#[test]
fn a_workspace_that_no_longer_opens_gives_way_to_home() {
    let (home, user_home) = (Folder::new(), workspace());
    let gone = Folder::new();
    let before = windows(&home);
    before.open(gone.path()).unwrap();
    drop(gone);

    let restored = windows(&home).restore(Some(user_home.path()));

    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].open.identity(), user_home.path().canonicalize().unwrap());
}

#[test]
fn a_workspace_saved_as_a_file_comes_back_as_that_file() {
    let (home, a) = (Folder::new(), workspace());
    let before = windows(&home);
    let opened = before.open(a.path()).unwrap();
    let file = a.path().join("app.yap-workspace");
    opened.open.save(&file, false).unwrap();
    before.changed();

    let restored = windows(&home).restore(None);

    assert_eq!(restored[0].open.identity(), file.canonicalize().unwrap());
}

#[test]
fn restoring_with_nothing_remembered_and_no_home_opens_nothing() {
    let home = Folder::new();

    assert!(windows(&home).restore(None).is_empty());
    assert!(windows(&home).reopen(Some(Path::new("/definitely/not/here"))).is_none());
}

#[test]
fn a_file_no_window_holds_goes_to_the_window_used_last() {
    let (home, (a, b)) = (Folder::new(), (workspace(), workspace()));
    let windows = windows(&home);
    let in_a = windows.open(a.path()).unwrap().id;
    let in_b = windows.open(b.path()).unwrap().id;
    let elsewhere = Folder::new();
    elsewhere.write("notes.md", "x");
    let file = elsewhere.path().join("notes.md");

    let first = windows.route_file(None, &file).unwrap().id;
    windows.used(in_a);
    let second = windows.route_file(None, &file).unwrap().id;

    assert_eq!((first, second), (in_b, in_a));
}

#[test]
fn a_file_a_window_holds_goes_there_before_the_window_used_last() {
    let (home, (a, b)) = (Folder::new(), (workspace(), workspace()));
    let windows = windows(&home);
    let in_a = windows.open(a.path()).unwrap().id;
    windows.open(b.path()).unwrap();

    let routed = windows.route_file(None, &a.path().join("src/lib.rs")).unwrap();

    assert_eq!(routed.id, in_a);
}

#[test]
fn a_file_with_no_window_open_has_no_window_to_go_to() {
    let home = Folder::new();

    let result = windows(&home).route_file(None, Path::new("/tmp/x"));

    assert!(matches!(result, Err(RouteError::NoWindow)), "{:?}", result.err());
}

#[test]
fn a_window_without_a_workspace_has_no_folders_and_starts_terminals_in_home() {
    let (home, user_home) = (Folder::new(), Folder::new());
    let windows = windows(&home);

    let opened = windows.open_empty(user_home.path());

    assert!(opened.created);
    assert!(opened.open.is_empty());
    assert_eq!(opened.open.workspace().root(), user_home.path());
    assert!(windows.route(None, None).is_ok());
}

#[test]
fn a_window_without_a_workspace_isnt_remembered_and_isnt_the_one_to_reopen() {
    let (home, a, user_home) = (Folder::new(), workspace(), Folder::new());
    let before = windows(&home);
    let empty = before.open_empty(user_home.path());
    before.open(a.path()).unwrap();
    before.quit();
    before.closed(empty.id);
    let closed_first = windows(&home);

    let restored = closed_first.restore(None);

    assert_eq!(restored.len(), 1);
    assert_eq!(identity(&closed_first, restored[0].id), a.path().canonicalize().unwrap());
}

#[test]
fn closing_a_window_without_a_workspace_leaves_the_workspace_closed_last() {
    let (home, a, user_home) = (Folder::new(), workspace(), Folder::new());
    let before = windows(&home);
    let in_a = before.open(a.path()).unwrap().id;
    before.closed(in_a);
    let empty = before.open_empty(user_home.path());
    before.closed(empty.id);

    let reopened = windows(&home).reopen(None).unwrap();

    assert_eq!(reopened.open.identity(), a.path().canonicalize().unwrap());
}

#[test]
fn a_window_without_a_workspace_cant_be_saved_as_one() {
    let (home, user_home) = (Folder::new(), Folder::new());
    let opened = windows(&home).open_empty(user_home.path());

    let result = opened.open.save(&user_home.path().join("app.yap-workspace"), false);

    assert!(result.is_err());
}

#[test]
fn two_opens_of_one_workspace_at_once_make_one_window() {
    let (home, app) = (Folder::new(), workspace());
    let windows = windows(&home);
    let barrier = std::sync::Barrier::new(2);

    let opened: Vec<_> = std::thread::scope(|scope| {
        let both = [(); 2].map(|()| {
            scope.spawn(|| {
                barrier.wait();
                windows.open(app.path()).unwrap()
            })
        });
        both.into_iter().map(|t| t.join().unwrap()).collect()
    });

    assert_eq!(windows.ids().len(), 1);
    assert_eq!(opened[0].id, opened[1].id);
    assert_eq!(opened.iter().filter(|o| o.created).count(), 1);
}

#[test]
fn two_files_shown_with_no_window_at_once_share_one_window_without_a_workspace() {
    let (home, user_home) = (Folder::new(), Folder::new());
    let windows = windows(&home);
    let barrier = std::sync::Barrier::new(2);

    let opened: Vec<_> = std::thread::scope(|scope| {
        let both = [(); 2].map(|()| {
            scope.spawn(|| {
                barrier.wait();
                windows.open_empty(user_home.path())
            })
        });
        both.into_iter().map(|t| t.join().unwrap()).collect()
    });

    assert_eq!(windows.ids().len(), 1);
    assert_eq!(opened[0].id, opened[1].id);
    assert_eq!(opened.iter().filter(|o| o.created).count(), 1);
}

#[test]
fn the_front_window_is_the_one_used_last() {
    let (home, (a, b)) = (Folder::new(), (workspace(), workspace()));
    let windows = windows(&home);
    assert_eq!(windows.front(), None);
    let in_a = windows.open(a.path()).unwrap().id;
    let in_b = windows.open(b.path()).unwrap().id;
    assert_eq!(windows.front(), Some(in_b));

    windows.used(in_a);

    assert_eq!(windows.front(), Some(in_a));
}

#[test]
fn a_workspace_opened_over_the_window_without_one_takes_that_window_in_place() {
    let (home, app, user_home) = (Folder::new(), workspace(), Folder::new());
    let windows = windows(&home);
    let empty = windows.open_empty(user_home.path());

    let opened = windows.open_replacing_empty(app.path()).unwrap();

    assert_eq!(opened.id, empty.id);
    assert!(opened.replaced && !opened.created);
    assert_eq!(windows.ids(), vec![empty.id]);
    assert_eq!(identity(&windows, empty.id), app.path().canonicalize().unwrap());
}

#[test]
fn a_workspace_opened_over_a_window_with_one_gets_a_window_of_its_own() {
    let (home, (a, b)) = (Folder::new(), (workspace(), workspace()));
    let windows = windows(&home);
    let in_a = windows.open(a.path()).unwrap().id;

    let opened = windows.open_replacing_empty(b.path()).unwrap();

    assert!(opened.created && !opened.replaced);
    assert_ne!(opened.id, in_a);
    assert_eq!(windows.ids().len(), 2);
}

#[test]
fn a_workspace_that_is_open_comes_forward_instead_of_taking_the_window_without_one() {
    let (home, app, user_home) = (Folder::new(), workspace(), Folder::new());
    let windows = windows(&home);
    let empty = windows.open_empty(user_home.path());
    let in_app = windows.open(app.path()).unwrap().id;
    windows.used(empty.id);

    let again = windows.open_replacing_empty(app.path()).unwrap();

    assert_eq!((again.id, again.created, again.replaced), (in_app, false, false));
    assert!(windows.get(empty.id).unwrap().is_empty());
}

#[test]
fn a_replaced_window_is_remembered_as_the_new_workspace() {
    let (home, app, user_home) = (Folder::new(), workspace(), Folder::new());
    let before = windows(&home);
    before.open_empty(user_home.path());
    before.open_replacing_empty(app.path()).unwrap();
    before.quit();

    let restored = windows(&home).restore(None);

    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].open.identity(), app.path().canonicalize().unwrap());
}
