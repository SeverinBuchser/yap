//! Seam A: the Workspace a window has open, in-process: Workspace files in both formats, the
//! environment and Settings they give, saving them, and following edits to them.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use yap_core::{
    OpenError, OpenWorkspace, Settings, WorkspaceFileError, checks_for_updates, create_settings, settings_file,
    step_zoom,
};

mod common;

use common::Folder;
use common::session::wait_until;

/// A folder with two Folders in it, `a` and `c`, for Workspace files to list.
fn home() -> Folder {
    let home = Folder::new();
    home.write("a/file.txt", "a");
    home.write("c/file.txt", "c");
    home
}

const FOLDERS: &str = r#""folders": [{ "path": "a" }, { "path": "c", "name": "Deployment" }]"#;

/// Opens `file` in `home` holding `text`.
fn open(home: &Folder, file: &str, text: &str) -> Arc<OpenWorkspace> {
    home.write(file, text);
    OpenWorkspace::open(&home.path().join(file), None).unwrap()
}

/// Opens a `.yap-workspace` that lists `a` and `c` and holds `rest`.
fn open_with(home: &Folder, rest: &str) -> Arc<OpenWorkspace> {
    open(home, "app.yap-workspace", &format!("{{ {FOLDERS}, {rest} }}"))
}

fn why_not(home: &Folder, text: &str) -> String {
    home.write("bad.yap-workspace", text);
    OpenWorkspace::open(&home.path().join("bad.yap-workspace"), None).err().expect("it opened").to_string()
}

fn names(open: &OpenWorkspace) -> Vec<String> {
    open.workspace().places().members().iter().map(|m| m.name.clone()).collect()
}

fn files(open: &OpenWorkspace) -> Vec<String> {
    open.workspace().files().into_iter().map(|f| f.path).collect()
}

/// Everything `open` had to say so far.
fn notices(open: &OpenWorkspace) -> Arc<Mutex<Vec<String>>> {
    let heard: Arc<Mutex<Vec<String>>> = Arc::default();
    let hears = Arc::clone(&heard);
    open.listen(move |notices| hears.lock().unwrap().extend(notices));
    heard
}

fn wait_for_notice(heard: &Mutex<Vec<String>>, text: &str) {
    wait_until(|| heard.lock().unwrap().iter().any(|n| n.contains(text)), &format!("never heard {text:?}"));
}

fn variable(open: &OpenWorkspace, key: &str) -> Option<String> {
    open.environment().0.into_iter().rev().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn read(path: &Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn a_yap_workspace_lists_its_folders_the_first_being_the_root() {
    let home = home();

    let open = open_with(&home, r#""unknown": 1"#);

    assert_eq!(open.workspace().root(), home.path().join("a"));
    assert_eq!(names(&open), ["a", "Deployment"]);
    assert_eq!(open.name(), "app");
}

#[test]
fn comments_and_trailing_commas_are_allowed() {
    let home = home();
    let text = "{\n  // where the code is\n  \"folders\": [ { \"path\": \"a\", /* \"c\" */ }, ],\n \"defaultAgent\": \"a//b,]\", }";

    let open = open(&home, "app.yap-workspace", text);

    assert_eq!((names(&open), open.settings().default_agent), (vec!["a".to_owned()], "a//b,]".to_owned()));
}

#[test]
fn a_code_workspace_holds_yaps_settings_in_its_settings() {
    let home = home();
    let text = format!(
        r#"{{ {FOLDERS}, "settings": {{ "editor.tabSize": 2, "yap.defaultAgent": "codex",
            "yap.font": {{ "size": 15 }}, "yap.environment": {{ "variables": {{ "A": "1" }} }}, "yap.ignore": ["*.txt"] }} }}"#
    );

    let open = open(&home, "app.code-workspace", &text);

    assert_eq!(open.settings(), Settings { default_agent: "codex".into(), font_size: 15.0, ..Settings::default() });
    assert_eq!((variable(&open, "A").as_deref(), files(&open)), (Some("1"), vec![]));
}

#[test]
fn a_workspace_file_that_cant_open_says_why() {
    let home = home();

    for (text, why) in [
        ("{ nope", "isn't valid JSON"),
        ("{}", "lists no Folders"),
        (r#"{ "folders": [] }"#, "lists no Folders"),
        (r#"{ "folders": [{ "path": "missing" }, { "path": "a" }] }"#, "it isn't a folder"),
    ] {
        let said = why_not(&home, text);
        assert!(said.contains(why), "{text}: {said}");
    }
}

#[test]
fn another_kind_of_file_isnt_opened_as_the_workspace() {
    let home = home();

    let result = OpenWorkspace::open(&home.path().join("a/file.txt"), None).map(drop);

    assert!(matches!(result, Err(OpenError::Neither(_))), "{result:?}");
}

#[test]
fn a_folder_that_doesnt_exist_is_left_out_and_said() {
    let home = home();

    let open = open(&home, "app.yap-workspace", r#"{ "folders": [{ "path": "a" }, { "path": "later" }] }"#);

    assert_eq!(names(&open), ["a"]);
    wait_for_notice(&notices(&open), "later doesn't exist");
}

#[test]
fn a_bad_value_is_ignored_and_said() {
    let home = home();

    let open = open_with(&home, r#""zoom": "big", "font": { "size": -1, "family": "Fira Code" }, "ignore": 3"#);

    assert_eq!(open.settings(), Settings { font_family: "Fira Code".into(), ..Settings::default() });
    let heard = notices(&open);
    for key in ["zoom should be", "font.size should be", "ignore should be"] {
        wait_for_notice(&heard, key);
    }
}

#[test]
fn ignored_files_are_left_out_of_every_folder() {
    let home = home();
    for file in ["a/vendor/x.js", "a/Cargo.lock", "c/deep/vendor/y.js"] {
        home.write(file, "");
    }

    let open = open_with(&home, r#""ignore": ["vendor/", "*.lock"]"#);

    assert_eq!(files(&open), ["file.txt", "file.txt"]);
    assert!(open.workspace().locate("a/vendor/x.js", home.path()).is_some(), "an ignored file no longer opens");
}

#[test]
fn the_variables_win_over_the_env_file() {
    let home = home();
    home.write("secrets/dev.env", "A=file\nB=file\n");

    let open = open_with(&home, r#""environment": { "variables": { "A": "variables" }, "file": "secrets/dev.env" }"#);

    assert_eq!((variable(&open, "A").as_deref(), variable(&open, "B").as_deref()), (Some("variables"), Some("file")));
}

#[test]
fn the_env_file_named_after_the_workspace_file_is_loaded() {
    let home = home();
    home.write("sb.wat.env", "A=1\n");

    let open = open(&home, "sb.wat.yap-workspace", &format!("{{ {FOLDERS} }}"));

    assert_eq!(variable(&open, "A").as_deref(), Some("1"));
}

#[test]
fn the_env_file_is_read_each_time_a_terminal_opens() {
    let home = home();
    let open = open_with(&home, r#""unknown": 1"#);
    assert_eq!(variable(&open, "A"), None);

    home.write("app.env", "A=1\n");

    assert_eq!(variable(&open, "A").as_deref(), Some("1"));
}

#[test]
fn an_env_file_is_plain_dotenv() {
    let home = home();
    let text = "# comment\n\nPLAIN=a b # comment\nexport EXPORTED = yes\nSINGLE='$HOME \\n'\nDOUBLE=\"a\\n\\\"b\\\" $HOME\" # c\nHASH=a#b\nEMPTY=\nLINES=\"one\ntwo\"\n";
    home.write("app.env", text);

    let (variables, problems) = open_with(&home, r#""unknown": 1"#).environment();

    let expected = [
        ("PLAIN", "a b"),
        ("EXPORTED", "yes"),
        ("SINGLE", "$HOME \\n"),
        ("DOUBLE", "a\n\"b\" $HOME"),
        ("HASH", "a#b"),
        ("EMPTY", ""),
        ("LINES", "one\ntwo"),
    ];
    assert_eq!(variables, expected.map(|(k, v)| (k.to_owned(), v.to_owned())));
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn a_bad_line_or_a_missing_env_file_is_said_and_the_rest_counts() {
    let home = home();
    home.write("app.env", "A=1\nnot a variable\nB=\"open\nC=3\n");
    let bad_line = open_with(&home, r#""unknown": 1"#);
    let missing =
        open(&home, "other.yap-workspace", &format!(r#"{{ {FOLDERS}, "environment": {{ "file": "x.env" }} }}"#));

    let (variables, problems) = bad_line.environment();

    assert_eq!(variables, [("A".to_owned(), "1".to_owned()), ("C".to_owned(), "3".to_owned())]);
    assert!(problems[0].contains("line 2 of") && problems[1].contains("line 3 of"), "{problems:?}");
    assert!(missing.environment().1[0].contains("can't read the env file"), "{:?}", missing.environment());
}

#[test]
fn yaps_own_variables_cant_be_overridden() {
    let home = home();

    let open = open_with(&home, r#""environment": { "variables": { "YAP_TERMINAL": "9", "YAP_ZDOTDIR": "/x" } }"#);

    assert_eq!(open.environment().0, []);
}

#[test]
fn a_plain_folder_is_saved_as_a_workspace_file_the_window_then_belongs_to() {
    let home = home();
    std::fs::create_dir(home.path().join("spaces")).unwrap();
    let open = OpenWorkspace::open(&home.path().join("a"), None).unwrap();
    let file = home.path().join("spaces/app.yap-workspace");

    open.save(&file, false).unwrap();

    assert_eq!(read(&file), serde_json::json!({ "folders": [{ "path": "../a" }] }));
    assert_eq!((open.file(), open.workspace().root()), (Some(file), home.path().join("a").as_path()));
}

#[test]
fn saving_keeps_yaps_settings_and_the_env_file() {
    let home = home();
    home.write("app.env", "A=1\n");
    home.write("app.code-workspace", "{}");
    let open = open_with(&home, r#""ignore": ["x"], "defaultAgent": "codex""#);
    let file = home.path().join("c/new.yap-workspace");

    open.save(&file, false).unwrap();

    let expected = serde_json::json!({
        "folders": [{ "path": "../a" }, { "path": ".", "name": "Deployment" }],
        "ignore": ["x"],
        "defaultAgent": "codex",
        "environment": { "file": "../app.env" },
    });
    assert_eq!(read(&file), expected);
    assert_eq!(variable(&open, "A").as_deref(), Some("1"));
}

#[test]
fn saving_over_a_code_workspace_keeps_what_isnt_yaps() {
    let home = home();
    let open = open_with(&home, r#""defaultAgent": "codex""#);
    let file = home.path().join("app.code-workspace");
    home.write(
        "app.code-workspace",
        r#"{ "folders": [], "tasks": { "v": 1 }, "settings": { "z": 1, "a": 2, "yap.zoom": 90 } } // c"#,
    );

    open.save(&file, true).unwrap();

    let text = std::fs::read_to_string(&file).unwrap();
    let expected = serde_json::json!({
        "folders": [{ "path": "a" }, { "path": "c", "name": "Deployment" }],
        "tasks": { "v": 1 },
        "settings": { "z": 1, "a": 2, "yap.defaultAgent": "codex" },
    });
    assert_eq!(read(&file), expected);
    assert!(text.find("\"z\":") < text.find("\"a\":"), "the settings lost their order: {text}");
}

#[test]
fn saving_needs_force_over_a_file_and_one_of_the_two_extensions() {
    let home = home();
    home.write("old.yap-workspace", "{}");
    let open = open_with(&home, r#""unknown": 1"#);

    let over = open.save(&home.path().join("old.yap-workspace"), false);
    let other = open.save(&home.path().join("app.json"), false);

    assert!(matches!(over, Err(WorkspaceFileError::Exists(_))), "{over:?}");
    assert!(matches!(other, Err(WorkspaceFileError::Extension(_))), "{other:?}");
}

#[test]
fn a_folder_added_to_the_workspace_file_is_a_folder_of_the_workspace_at_once() {
    let home = home();
    home.write("b/file.txt", "b");
    let open = open(&home, "app.yap-workspace", r#"{ "folders": [{ "path": "a" }], "zoom": 90 }"#);

    open.add_folder(&home.path().join("b")).unwrap();

    assert_eq!(names(&open), ["a", "b"]);
    let written = read(&home.path().join("app.yap-workspace"));
    assert_eq!(written, serde_json::json!({ "folders": [{ "path": "a" }, { "path": "b" }], "zoom": 90 }));
}

#[test]
fn a_folder_the_workspace_has_already_isnt_added_again() {
    let home = home();
    let open = open_with(&home, r#""zoom": 90"#);

    open.add_folder(&home.path().join("c")).unwrap();

    assert_eq!(read(&home.path().join("app.yap-workspace"))["folders"].as_array().unwrap().len(), 2);
}

#[test]
fn a_folder_cant_be_added_without_a_workspace_file() {
    let home = home();
    let open = OpenWorkspace::open(&home.path().join("a"), None).unwrap();

    let refused = open.add_folder(&home.path().join("c"));

    assert!(matches!(refused, Err(WorkspaceFileError::NoFile)), "{refused:?}");
}

#[test]
fn an_edit_to_the_workspace_file_changes_its_folders_and_settings_at_once() {
    let home = home();
    let open = open_with(&home, r#""zoom": 90"#);

    home.write("app.yap-workspace", r#"{ "folders": [{ "path": "c" }], "zoom": 120 }"#);

    wait_until(|| open.settings().zoom == 120.0, "the edit never applied");
    assert_eq!(names(&open), ["c"]);
}

#[test]
fn an_edit_that_breaks_the_workspace_file_keeps_the_last_good_version_and_says_so() {
    let home = home();
    let open = open_with(&home, r#""zoom": 90"#);
    let heard = notices(&open);

    home.write("app.yap-workspace", "{ nope");

    wait_for_notice(&heard, "yap keeps the Workspace as it was");
    assert_eq!((open.settings().zoom, names(&open).len()), (90.0, 2));
}

#[test]
fn a_workspace_file_that_broke_is_still_the_one_thats_open() {
    let home = home();
    let open = open_with(&home, r#""zoom": 90"#);

    home.write("app.yap-workspace", "{ nope");

    assert!(open.is(&home.path().join("app.yap-workspace")).unwrap());
}

#[test]
fn after_saving_edits_to_the_new_file_apply() {
    let home = home();
    let open = open_with(&home, r#""zoom": 90"#);
    open.save(&home.path().join("new.yap-workspace"), false).unwrap();

    home.write("new.yap-workspace", r#"{ "folders": [{ "path": "c" }] }"#);

    wait_until(|| names(&open) == ["c"], "the edit never applied");
}

/// The folder `a` opened with a settings file holding `text`.
fn with_settings(home: &Folder, text: &str) -> Arc<OpenWorkspace> {
    home.write("config/settings.json", text);
    OpenWorkspace::open(&home.path().join("a"), Some(home.path().join("config/settings.json"))).unwrap()
}

#[test]
fn without_a_settings_file_every_setting_has_its_default() {
    let home = home();

    let open = OpenWorkspace::open(&home.path().join("a"), Some(home.path().join("missing.json"))).unwrap();

    let settings = open.settings();
    assert_eq!((settings.font_family.as_str(), settings.font_size), ("Menlo", 13.0));
    assert_eq!((settings.zoom, settings.default_agent.as_str()), (100.0, "claude"));
}

#[test]
fn the_settings_file_sets_only_what_it_holds() {
    let home = home();

    let open = with_settings(&home, r#"{ "font": { "size": 14, }, "defaultAgent": "codex" /* ! */ }"#);

    assert_eq!(open.settings(), Settings { font_size: 14.0, default_agent: "codex".into(), ..Settings::default() });
}

#[test]
fn a_workspace_file_overrides_the_settings_key_by_key() {
    let home = home();
    home.write("settings.json", r#"{ "font": { "family": "Fira Code", "size": 14 }, "zoom": 110 }"#);
    home.write("app.yap-workspace", &format!(r#"{{ {FOLDERS}, "font": {{ "size": 20 }} }}"#));

    let open =
        OpenWorkspace::open(&home.path().join("app.yap-workspace"), Some(home.path().join("settings.json"))).unwrap();

    let expected = Settings { font_family: "Fira Code".into(), font_size: 20.0, zoom: 110.0, ..Settings::default() };
    assert_eq!(open.settings(), expected);
}

#[test]
fn an_edit_to_the_settings_applies_at_once() {
    let home = home();
    let open = with_settings(&home, "{}");

    home.write("config/settings.json", r#"{ "font": { "size": 18 } }"#);

    wait_until(|| open.settings().font_size == 18.0, "the edit never applied");
}

#[test]
fn an_edit_to_settings_that_are_a_link_applies_at_once() {
    let home = home();
    home.write("dotfiles/yap.json", "{}");
    let link = home.path().join("settings.json");
    std::os::unix::fs::symlink(home.path().join("dotfiles/yap.json"), &link).unwrap();
    let open = OpenWorkspace::open(&home.path().join("a"), Some(link)).unwrap();

    home.write("dotfiles/yap.json", r#"{ "zoom": 80 }"#);

    wait_until(|| open.settings().zoom == 80.0, "the edit never applied");
}

#[test]
fn settings_that_break_keep_the_last_good_ones_and_say_so() {
    let home = home();
    let open = with_settings(&home, r#"{ "zoom": 80 }"#);
    let heard = notices(&open);

    home.write("config/settings.json", "{ nope");

    wait_for_notice(&heard, "yap keeps the Settings it had");
    assert_eq!(open.settings().zoom, 80.0);
}

#[test]
fn the_default_agent_is_a_command_without_flags() {
    let home = home();

    let open = with_settings(&home, r#"{ "defaultAgent": "claude --continue" }"#);

    assert_eq!(open.settings().default_agent, "claude");
    wait_for_notice(&notices(&open), "defaultAgent should be a command name");
}

#[test]
fn the_settings_file_is_yaps_own_for_each_kind_of_build() {
    let home = |key: &str| (key == "HOME").then(|| "/home/me".to_owned());
    let named = |key: &str| (key == "YAP_SETTINGS").then(|| "/tmp/s.json".to_owned());

    let files = [settings_file(false, home), settings_file(true, home), settings_file(false, named)];

    let expected = ["/home/me/.config/yap/settings.json", "/home/me/.config/yap-dev/settings.json", "/tmp/s.json"];
    assert_eq!(files, expected.map(|f| Some(PathBuf::from(f))));
}

#[test]
fn linux_follows_xdg_config_home_for_the_settings_file_and_macos_does_not() {
    let env = |key: &str| match key {
        "HOME" => Some("/home/me".to_owned()),
        "XDG_CONFIG_HOME" => Some("/xdg/config".to_owned()),
        _ => None,
    };

    let file = settings_file(false, env);

    let expected =
        if cfg!(target_os = "linux") { "/xdg/config/yap/settings.json" } else { "/home/me/.config/yap/settings.json" };
    assert_eq!(file, Some(PathBuf::from(expected)));
}

#[test]
fn a_relative_xdg_config_home_is_ignored() {
    let env = |key: &str| match key {
        "HOME" => Some("/home/me".to_owned()),
        "XDG_CONFIG_HOME" => Some("config".to_owned()),
        _ => None,
    };

    let file = settings_file(false, env);

    assert_eq!(file, Some(PathBuf::from("/home/me/.config/yap/settings.json")));
}

#[test]
fn a_settings_file_is_created_empty_and_never_changed() {
    let home = home();
    let (new, old) = (home.path().join("config/new.json"), home.path().join("old.json"));
    home.write("old.json", "mine");

    create_settings(&new).unwrap();
    create_settings(&old).unwrap();

    let text = |path: &Path| std::fs::read_to_string(path).unwrap();
    assert_eq!((text(&new).as_str(), text(&old).as_str()), ("{}\n", "mine"));
}

#[test]
fn the_zoom_steps_by_ten_percent_between_50_and_200() {
    let zooms = [step_zoom(100.0, 1), step_zoom(100.0, -1), step_zoom(200.0, 1), step_zoom(50.0, -1)];

    assert_eq!(zooms, [110.0, 90.0, 200.0, 50.0]);
}

#[test]
fn yap_checks_for_updates_unless_your_settings_say_not() {
    let home = home();

    let default = OpenWorkspace::open(&home.path().join("a"), Some(home.path().join("missing.json"))).unwrap();
    let off = with_settings(&home, r#"{ "checkForUpdates": false }"#);

    assert_eq!((default.settings().check_for_updates, off.settings().check_for_updates), (true, false));
}

#[test]
fn the_update_check_follows_your_settings_file_without_any_window_open() {
    let home = home();
    home.write("off.json", r#"{ "checkForUpdates": false }"#);
    home.write("broken.json", "{ nope");

    let read = |file: &str| checks_for_updates(Some(&home.path().join(file)));

    assert_eq!((read("off.json"), read("missing.json"), read("broken.json")), (false, true, true));
    assert!(checks_for_updates(None));
}

#[test]
fn a_workspace_file_cannot_turn_the_update_check_back_on() {
    let home = home();
    home.write("settings.json", r#"{ "checkForUpdates": false }"#);
    home.write("app.yap-workspace", &format!(r#"{{ {FOLDERS}, "checkForUpdates": true }}"#));
    home.write("app.code-workspace", &format!(r#"{{ {FOLDERS}, "settings": {{ "yap.checkForUpdates": true }} }}"#));

    let settings = |file: &str| {
        let open = OpenWorkspace::open(&home.path().join(file), Some(home.path().join("settings.json"))).unwrap();
        open.settings().check_for_updates
    };

    assert_eq!((settings("app.yap-workspace"), settings("app.code-workspace")), (false, false));
}

#[test]
fn a_workspace_file_cannot_turn_the_update_check_off() {
    let home = home();
    home.write("app.yap-workspace", &format!(r#"{{ {FOLDERS}, "checkForUpdates": false }}"#));

    let open =
        OpenWorkspace::open(&home.path().join("app.yap-workspace"), Some(home.path().join("none.json"))).unwrap();

    assert!(open.settings().check_for_updates);
}

#[test]
fn a_bad_update_check_setting_is_ignored_and_reported() {
    let home = home();
    let open = with_settings(&home, r#"{ "checkForUpdates": "no" }"#);

    let notices = Arc::new(Mutex::new(Vec::new()));
    let heard = Arc::clone(&notices);
    open.listen(move |told| heard.lock().unwrap().extend(told));

    let notices = notices.lock().unwrap();
    assert!(open.settings().check_for_updates);
    assert!(notices.iter().any(|n| n.contains("checkForUpdates")), "{notices:?}");
}

fn words(commands: Vec<Vec<std::ffi::OsString>>) -> Vec<Vec<String>> {
    commands.into_iter().map(|c| c.into_iter().map(|w| w.to_string_lossy().into_owned()).collect()).collect()
}

#[test]
fn the_settings_open_in_the_default_text_editor_before_anything_else() {
    let commands =
        words(yap_core::text_editor_commands(Path::new("/c/settings.json"), Some("org.gnome.TextEditor.desktop\n")));

    let expected: &[&[&str]] = if cfg!(target_os = "macos") {
        &[&["/usr/bin/open", "-t", "/c/settings.json"]]
    } else {
        &[&["gtk-launch", "org.gnome.TextEditor.desktop", "/c/settings.json"], &["xdg-open", "/c/settings.json"]]
    };
    assert_eq!(commands, expected);
}

#[test]
fn without_a_default_text_editor_linux_asks_xdg_open() {
    let commands = words(yap_core::text_editor_commands(Path::new("/c/settings.json"), None));

    let expected: &[&[&str]] = if cfg!(target_os = "macos") {
        &[&["/usr/bin/open", "-t", "/c/settings.json"]]
    } else {
        &[&["xdg-open", "/c/settings.json"]]
    };
    assert_eq!(commands, expected);
}
