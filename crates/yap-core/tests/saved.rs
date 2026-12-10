//! Seam A: what yap saves of a Workspace, in-process, in real folders in the temp folder.

use std::path::{Path, PathBuf};

use yap_core::{Card, Conversation, FileName, Frame, Node, RestorePoint, Saved, SavedError, Saver, Store, data_folder};

mod common;

use common::Folder;

const WORKSPACE: &str = "/code/app.yap-workspace";

fn terminal(session: Option<u32>, dir: Option<&str>, conversation: Option<&str>) -> Card {
    let conversation = conversation.map(|id| Conversation { agent: "claude".into(), id: id.into() });
    Card::Terminal { session, dir: dir.map(PathBuf::from), conversation }
}

fn leaf(card: Card) -> Node {
    Node::Leaf { card, used: 0 }
}

fn saver(folder: &Folder) -> (Store, Saver) {
    let store = Store::new(folder.path().join("yap"));
    (store.clone(), Saver::new(store, Saved::default()))
}

fn no_session(_: u32) -> Option<RestorePoint> {
    None
}

fn load(store: &Store) -> Saved {
    store.load(Path::new(WORKSPACE)).unwrap().expect("nothing was saved")
}

#[test]
fn a_layout_comes_back_as_it_was() {
    let folder = Folder::new();
    let (store, saver) = saver(&folder);
    let viewer = Card::Viewer {
        files: vec![FileName { root: "/code/a".into(), path: "x.md".into() }],
        at: 0,
        mode: Some("code".into()),
    };
    let layout = Node::Row {
        kids: vec![
            leaf(terminal(None, Some("/code"), Some("c-1"))),
            Node::Stack {
                kids: vec![
                    Node::Leaf { card: viewer, used: 2 },
                    Node::Leaf { card: Card::History { root: "/code/a".into(), path: None }, used: 1 },
                    leaf(Card::Search),
                    leaf(Card::Settings),
                ],
                sizes: vec![1.0, 1.0, 1.0, 1.0],
            },
        ],
        sizes: vec![1.0, 2.5],
    };

    saver.set_layout(layout.clone()).unwrap();
    saver.set_zoom(Some(120.0));
    saver.save(Path::new(WORKSPACE), no_session).unwrap();

    assert_eq!(load(&store), Saved { layout: Some(layout), frame: None, zoom: Some(120.0) });
}

#[test]
fn a_running_terminal_is_saved_where_its_session_is() {
    let folder = Folder::new();
    let (store, saver) = saver(&folder);
    saver.set_layout(leaf(terminal(Some(3), Some("/old"), Some("old")))).unwrap();

    let point = RestorePoint { dir: Some("/new".into()), conversation: None };
    saver.save(Path::new(WORKSPACE), |id| (id == 3).then(|| point.clone())).unwrap();

    assert_eq!(load(&store).layout, Some(leaf(terminal(None, Some("/new"), None))));
}

#[test]
fn a_terminal_that_hasnt_started_keeps_what_it_would_pick_up() {
    let folder = Folder::new();
    let (store, saver) = saver(&folder);
    saver.set_layout(leaf(terminal(None, Some("/old"), Some("old")))).unwrap();

    saver.save(Path::new(WORKSPACE), no_session).unwrap();

    assert_eq!(load(&store).layout, Some(leaf(terminal(None, Some("/old"), Some("old")))));
}

#[test]
fn each_workspace_has_an_entry_of_its_own() {
    let folder = Folder::new();
    let (store, saver) = saver(&folder);
    saver.set_layout(leaf(Card::Search)).unwrap();
    saver.save(Path::new(WORKSPACE), no_session).unwrap();

    // `yap save`: what's open carries on under the new file.
    saver.set_layout(leaf(terminal(None, None, None))).unwrap();
    saver.save(Path::new("/code/new.yap-workspace"), no_session).unwrap();

    assert_eq!(load(&store).layout, Some(leaf(Card::Search)));
    let new = store.load(Path::new("/code/new.yap-workspace")).unwrap().unwrap();
    assert_eq!(new.layout, Some(leaf(terminal(None, None, None))));
}

#[test]
fn nothing_is_saved_once_yap_is_quitting() {
    let folder = Folder::new();
    let (store, saver) = saver(&folder);
    saver.set_layout(leaf(terminal(None, None, None))).unwrap();
    saver.save(Path::new(WORKSPACE), no_session).unwrap();

    saver.close();
    saver.set_layout(leaf(Card::Search)).unwrap();
    saver.save(Path::new(WORKSPACE), no_session).unwrap();

    assert_eq!(load(&store).layout, Some(leaf(terminal(None, None, None))));
}

#[test]
fn a_layout_that_couldnt_come_back_isnt_taken() {
    let folder = Folder::new();
    let (_, saver) = saver(&folder);

    let result = saver.set_layout(Node::Row { kids: vec![leaf(Card::Search)], sizes: vec![] });

    assert!(matches!(result, Err(SavedError::Layout(_))), "{result:?}");
}

#[test]
fn a_workspace_that_was_never_open_has_nothing_saved() {
    let folder = Folder::new();

    let (store, _) = saver(&folder);

    assert_eq!((store.load(Path::new(WORKSPACE)).unwrap(), store.windows()), (None, vec![]));
}

#[test]
fn what_cant_be_read_is_said() {
    let folder = Folder::new();
    let (store, saver) = saver(&folder);
    saver.set_layout(leaf(Card::Search)).unwrap();
    saver.save(Path::new(WORKSPACE), no_session).unwrap();
    let entry = std::fs::read_dir(folder.path().join("yap/workspaces")).unwrap().next().unwrap().unwrap().path();

    let no_sizes = format!(
        r#"{{ "workspace": "{WORKSPACE}", "saved": {{ "layout": {{ "type": "row", "kids": [], "sizes": [] }} }} }}"#
    );
    for text in ["{ nope", "{}", &no_sizes] {
        std::fs::write(&entry, text).unwrap();
        let result = store.load(Path::new(WORKSPACE));
        assert!(matches!(result, Err(SavedError::Read { .. })), "{text}: {result:?}");
    }
}

const SCREEN: Frame = Frame { x: 0.0, y: 0.0, width: 1500.0, height: 900.0, fullscreen: false };

#[test]
fn a_window_in_full_screen_keeps_the_place_it_goes_back_to() {
    let folder = Folder::new();
    let (store, saver) = saver(&folder);
    let frame = Frame { x: 40.0, y: 50.0, width: 800.0, height: 600.0, fullscreen: false };
    saver.set_layout(leaf(Card::Search)).unwrap();

    saver.set_frame(frame);
    saver.set_frame(Frame { fullscreen: true, ..SCREEN });
    saver.save(Path::new(WORKSPACE), no_session).unwrap();

    assert_eq!(load(&store).frame, Some(Frame { fullscreen: true, ..frame }));
}

#[test]
fn a_window_on_a_screen_stays_where_it_is() {
    let frame = Frame { x: -300.0, y: 50.0, width: 800.0, height: 600.0, fullscreen: false };

    assert_eq!(frame.on_screen(&[SCREEN]), frame);
}

#[test]
fn a_window_whose_screen_is_gone_keeps_its_size_and_moves_onto_another() {
    let frame = Frame { x: 4000.0, y: 50.0, width: 800.0, height: 600.0, fullscreen: false };

    assert_eq!(frame.on_screen(&[SCREEN]), Frame { x: 350.0, y: 150.0, ..frame });
}

#[test]
fn a_debug_build_keeps_its_data_apart() {
    let home = |key: &str| (key == "HOME").then(|| "/home/me".to_owned());

    let folders =
        [data_folder(false, home), data_folder(true, home)].map(|f| f.unwrap().file_name().unwrap().to_owned());

    assert_eq!(folders, ["yap", "yap-dev"]);
}

#[test]
fn linux_keeps_its_data_in_xdg_state_home_and_macos_in_application_support() {
    let env = |key: &str| match key {
        "HOME" => Some("/home/me".to_owned()),
        "XDG_STATE_HOME" => Some("/xdg/state".to_owned()),
        _ => None,
    };

    let folder = data_folder(false, env);

    let expected =
        if cfg!(target_os = "linux") { "/xdg/state/yap" } else { "/home/me/Library/Application Support/yap" };
    assert_eq!(folder, Some(PathBuf::from(expected)));
}

#[test]
fn without_xdg_state_home_linux_keeps_its_data_in_local_state() {
    let home = |key: &str| (key == "HOME").then(|| "/home/me".to_owned());

    let folder = data_folder(false, home);

    let expected = if cfg!(target_os = "linux") {
        "/home/me/.local/state/yap"
    } else {
        "/home/me/Library/Application Support/yap"
    };
    assert_eq!(folder, Some(PathBuf::from(expected)));
}

#[test]
fn a_plugins_card_comes_back_with_the_input_it_was_opened_with() {
    let folder = Folder::new();
    let (store, saver) = saver(&folder);
    let card = Card::Plugin { name: "docker".into(), input: serde_json::json!({ "all": true }) };
    let layout = Node::Row { kids: vec![leaf(terminal(None, None, None)), leaf(card)], sizes: vec![1.0, 1.0] };

    saver.set_layout(layout.clone()).unwrap();
    saver.save(Path::new(WORKSPACE), no_session).unwrap();

    assert_eq!(load(&store).layout, Some(layout));
}
