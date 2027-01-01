//! Seam A: the Settings Card's side of the core, in-process: what it shows of your settings file and
//! the Workspace file, and how a change is validated and written back, applied at once.

use std::sync::Arc;

use serde_json::{Value, json};
use yap_core::{Appearance, OpenWorkspace, Plugins, ScopeView, SettingsError, SettingsScope, installed_fonts};

mod common;

use common::Folder;

const SETTINGS: &str = "config/settings.json";

/// A home with the folder `a`, your settings file holding `settings` and, when given, the Workspace file
/// `file` holding `workspace`, opened.
fn open(home: &Folder, settings: &str, workspace: Option<(&str, &str)>) -> Arc<OpenWorkspace> {
    home.write("a/file.txt", "a");
    home.write(SETTINGS, settings);
    let target = match workspace {
        Some((name, text)) => {
            home.write(name, text);
            home.path().join(name)
        }
        None => home.path().join("a"),
    };
    OpenWorkspace::open(&target, Some(home.path().join(SETTINGS))).unwrap()
}

fn read(home: &Folder, path: &str) -> String {
    std::fs::read_to_string(home.path().join(path)).unwrap()
}

fn json_of(home: &Folder, path: &str) -> Value {
    serde_json::from_str(&read(home, path)).unwrap()
}

fn keys_of(home: &Folder, path: &str) -> Vec<String> {
    json_of(home, path).as_object().unwrap().keys().cloned().collect()
}

fn state<'a>(scope: &'a ScopeView, key: &str) -> &'a yap_core::SettingState {
    scope.values.iter().find(|s| s.key == key).unwrap_or_else(|| panic!("no setting {key}"))
}

const YAP_WORKSPACE: &str = r#"{ "folders": [{ "path": "a" }], "ignore": ["x"], "zoom": 150 }"#;
const CODE_WORKSPACE: &str = r#"{
  // Cursor's own
  "folders": [{ "path": "a" }],
  "settings": { "editor.tabSize": 2, "yap.ignore": ["x"], "yap.zoom": 150 }
}"#;

#[test]
fn it_lists_every_setting_with_its_default_and_its_description_from_the_docs() {
    let home = Folder::new();

    let view = open(&home, "{}", None).settings_view();

    let keys: Vec<&str> = view.settings.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(keys, ["font.family", "font.size", "zoom", "defaultAgent", "theme", "checkForUpdates"]);
    let size = &view.settings[1];
    assert_eq!(size.default, json!(13));
    assert_eq!(size.description, "The font size of Terminals only");
    assert!(view.settings[2].description.starts_with("The window's zoom, in percent"));
    assert!(!view.settings[4].description.contains("](")); // links are text
    assert!(view.settings[5].you_only && !view.settings[0].you_only);
}

#[test]
fn it_says_what_the_settings_file_sets_and_what_each_setting_is_now() {
    let home = Folder::new();

    let view = open(&home, r#"{ "font": { "size": 15 }, "zoom": 120 }"#, None).settings_view();

    let you = view.you;
    assert_eq!(you.error, None);
    assert_eq!(state(&you, "font.size").value, Some(json!(15)));
    assert_eq!(state(&you, "font.size").shown, json!(15));
    assert_eq!(state(&you, "font.family").value, None);
    assert_eq!(state(&you, "font.family").shown, json!("Menlo"));
    assert_eq!(state(&you, "theme").shown, json!("Aura Dark"));
}

#[test]
fn it_lists_every_theme_with_its_appearance_and_colours() {
    let home = Folder::new();

    let view = open(&home, "{}", None).settings_view();

    let names: Vec<&str> = view.themes.iter().map(|t| t.name.as_str()).collect();
    assert!(names.contains(&"Aura Dark") && names.contains(&"Aura Light"));
    assert!(view.themes[0].colors.contains_key("background"));
}

#[test]
fn a_bad_value_shows_next_to_its_key_and_the_setting_stays_as_it_was() {
    let home = Folder::new();

    let view = open(&home, r#"{ "zoom": 500, "defaultAgent": "a b" }"#, None).settings_view();

    let zoom = state(&view.you, "zoom");
    assert_eq!(zoom.value, Some(json!(500)));
    assert!(zoom.problem.as_deref().unwrap().contains("zoom should be a number from 50 to 200"));
    assert_eq!(zoom.shown, json!(100));
    assert!(state(&view.you, "defaultAgent").problem.is_some());
    assert_eq!(state(&view.you, "font.size").problem, None);
}

#[test]
fn a_change_is_written_to_the_settings_file_and_applies_at_once() {
    let home = Folder::new();
    let open = open(&home, "{}", None);

    open.change_setting(SettingsScope::You, "font.size", Some(json!(16))).unwrap();

    assert_eq!(json_of(&home, SETTINGS), json!({ "font": { "size": 16 } }));
    assert_eq!(open.settings().font_size, 16.0);
    assert_eq!(state(&open.settings_view().you, "font.size").value, Some(json!(16)));
}

#[test]
fn a_change_creates_the_settings_file_when_there_is_none() {
    let home = Folder::new();
    home.write("a/file.txt", "a");
    let file = home.path().join("fresh/settings.json");
    let open = OpenWorkspace::open(&home.path().join("a"), Some(file.clone())).unwrap();

    open.change_setting(SettingsScope::You, "zoom", Some(json!(110))).unwrap();

    assert_eq!(serde_json::from_str::<Value>(&std::fs::read_to_string(file).unwrap()).unwrap(), json!({ "zoom": 110 }));
}

#[test]
fn a_change_keeps_the_order_of_the_keys_and_drops_comments() {
    let home = Folder::new();
    let text = "{\n  // my font\n  \"zoom\": 120, /* big */\n  \"defaultAgent\": \"codex\",\n  \"other\": [1, 2,],\n}";
    let open = open(&home, text, None);

    open.change_setting(SettingsScope::You, "zoom", Some(json!(130))).unwrap();
    open.change_setting(SettingsScope::You, "theme", Some(json!("Aura Light"))).unwrap();

    assert_eq!(keys_of(&home, SETTINGS), ["zoom", "defaultAgent", "other", "theme"]);
    assert_eq!(json_of(&home, SETTINGS)["other"], json!([1, 2]));
    assert!(!read(&home, SETTINGS).contains("//"));
    assert!(read(&home, SETTINGS).ends_with("}\n"));
}

#[test]
fn it_still_reads_a_file_with_comments_and_trailing_commas() {
    let home = Folder::new();

    let view = open(&home, "{ // c\n \"zoom\": 120, }", None).settings_view();

    assert_eq!(view.you.error, None);
    assert_eq!(state(&view.you, "zoom").value, Some(json!(120)));
}

#[test]
fn a_change_that_changes_nothing_leaves_the_file_with_its_comments() {
    let home = Folder::new();
    let text = "{ // keep me\n \"zoom\": 120 }";
    let open = open(&home, text, None);

    open.change_setting(SettingsScope::You, "zoom", Some(json!(120))).unwrap();
    open.change_setting(SettingsScope::You, "defaultAgent", None).unwrap();

    assert_eq!(read(&home, SETTINGS), text);
}

#[test]
fn setting_a_key_back_to_its_default_removes_it() {
    let home = Folder::new();
    let open = open(
        &home,
        r#"{ "zoom": 120, "defaultAgent": "codex", "checkForUpdates": false, "theme": "Aura Light" }"#,
        None,
    );

    open.change_setting(SettingsScope::You, "zoom", Some(json!(100.0))).unwrap();
    open.change_setting(SettingsScope::You, "defaultAgent", Some(json!("claude"))).unwrap();
    open.change_setting(SettingsScope::You, "checkForUpdates", Some(json!(true))).unwrap();
    open.change_setting(SettingsScope::You, "theme", Some(json!("Aura Dark"))).unwrap();

    assert_eq!(json_of(&home, SETTINGS), json!({}));
}

#[test]
fn resetting_a_setting_removes_its_key_and_an_emptied_font_object() {
    let home = Folder::new();
    let open = open(&home, r#"{ "font": { "family": "Fira Code", "size": 15 }, "zoom": 120 }"#, None);

    open.change_setting(SettingsScope::You, "font.size", None).unwrap();
    assert_eq!(json_of(&home, SETTINGS), json!({ "font": { "family": "Fira Code" }, "zoom": 120 }));
    open.change_setting(SettingsScope::You, "font.family", None).unwrap();

    assert_eq!(json_of(&home, SETTINGS), json!({ "zoom": 120 }));
    assert_eq!(open.settings().font_family, "Menlo");
}

#[test]
fn a_theme_with_modes_is_written_as_the_object() {
    let home = Folder::new();
    let open = open(&home, "{}", None);
    let theme = json!({ "mode": "system", "light": "Aura Light", "dark": "Aura Dark" });

    open.change_setting(SettingsScope::You, "theme", Some(theme.clone())).unwrap();

    assert_eq!(json_of(&home, SETTINGS), json!({ "theme": theme }));
    assert!(open.settings().theme.follows_system());
}

#[test]
fn reset_all_leaves_an_empty_object() {
    let home = Folder::new();
    let open = open(
        &home,
        r#"{ // c
      "zoom": 120, "unknown": 1, "checkForUpdates": false }"#,
        None,
    );

    open.reset_settings(SettingsScope::You).unwrap();

    assert_eq!(read(&home, SETTINGS), "{}\n");
    assert_eq!(open.settings().zoom, 100.0);
}

#[test]
fn a_value_the_core_wouldn_t_use_is_refused_and_nothing_is_written() {
    let home = Folder::new();
    let text = r#"{ "zoom": 120 }"#;
    let open = open(&home, text, None);

    let bad = [
        ("zoom", json!(500)),
        ("zoom", json!("big")),
        ("defaultAgent", json!("claude --x")),
        ("font.size", json!(2)),
        ("font.family", json!("")),
        ("theme", json!(3)),
        ("theme", json!({ "mode": "dusk" })),
        ("checkForUpdates", json!("yes")),
    ];
    for (key, value) in bad {
        let error = open.change_setting(SettingsScope::You, key, Some(value.clone())).unwrap_err();
        assert!(matches!(error, SettingsError::Rejected(_)), "{key} = {value}: {error}");
    }
    let unknown = open.change_setting(SettingsScope::You, "font", Some(json!({ "size": 14 }))).unwrap_err();

    assert!(matches!(unknown, SettingsError::Unknown(_)));
    assert_eq!(read(&home, SETTINGS), text);
}

#[test]
fn while_the_settings_file_isn_t_valid_json_nothing_is_written_and_it_says_so() {
    let home = Folder::new();
    let text = r#"{ "zoom": 120 "#;
    let open = open(&home, text, None);

    let error = open.change_setting(SettingsScope::You, "zoom", Some(json!(130))).unwrap_err();
    let reset = open.reset_settings(SettingsScope::You).unwrap_err();

    assert!(matches!(error, SettingsError::NotJson { .. }), "{error}");
    assert!(matches!(reset, SettingsError::NotJson { .. }));
    assert_eq!(read(&home, SETTINGS), text);
    let view = open.settings_view();
    assert!(view.you.error.as_deref().unwrap().contains("isn't valid JSON"));
    assert!(view.you.values.iter().all(|s| s.value.is_none()));
}

#[test]
fn the_workspace_scope_exists_only_with_a_workspace_file() {
    let home = Folder::new();
    let open = open(&home, "{}", None);

    let view = open.settings_view();
    let error = open.change_setting(SettingsScope::Workspace, "zoom", Some(json!(130))).unwrap_err();

    assert!(view.workspace.is_none());
    assert!(matches!(error, SettingsError::NoWorkspaceFile));
}

#[test]
fn a_yap_workspace_file_holds_the_setting_plainly_and_keeps_the_rest() {
    let home = Folder::new();
    let open = open(&home, "{}", Some(("w.yap-workspace", YAP_WORKSPACE)));

    open.change_setting(SettingsScope::Workspace, "font.size", Some(json!(15))).unwrap();

    assert_eq!(
        json_of(&home, "w.yap-workspace"),
        json!({ "folders": [{ "path": "a" }], "ignore": ["x"], "zoom": 150, "font": { "size": 15 } })
    );
    assert_eq!(open.settings().font_size, 15.0);
    assert_eq!(read(&home, SETTINGS), "{}");
}

#[test]
fn a_code_workspace_file_holds_the_setting_under_yap_and_keeps_the_rest() {
    let home = Folder::new();
    let open = open(&home, "{}", Some(("w.code-workspace", CODE_WORKSPACE)));

    open.change_setting(SettingsScope::Workspace, "defaultAgent", Some(json!("codex"))).unwrap();

    assert_eq!(
        json_of(&home, "w.code-workspace"),
        json!({ "folders": [{ "path": "a" }], "settings": {
            "editor.tabSize": 2, "yap.ignore": ["x"], "yap.zoom": 150, "yap.defaultAgent": "codex" } })
    );
    assert_eq!(open.settings().default_agent, "codex");
}

#[test]
fn a_code_workspace_file_without_settings_gets_them() {
    let home = Folder::new();
    let open = open(&home, "{}", Some(("w.code-workspace", r#"{ "folders": [{ "path": "a" }] }"#)));

    open.change_setting(SettingsScope::Workspace, "zoom", Some(json!(90))).unwrap();

    assert_eq!(json_of(&home, "w.code-workspace")["settings"], json!({ "yap.zoom": 90 }));
}

#[test]
fn in_a_workspace_the_default_is_kept_since_it_overrides_what_you_set() {
    let home = Folder::new();
    let open = open(&home, r#"{ "zoom": 120 }"#, Some(("w.yap-workspace", YAP_WORKSPACE)));

    open.change_setting(SettingsScope::Workspace, "zoom", Some(json!(100))).unwrap();
    assert_eq!(json_of(&home, "w.yap-workspace")["zoom"], json!(100));
    assert_eq!(open.settings().zoom, 100.0);
    open.change_setting(SettingsScope::Workspace, "zoom", None).unwrap();

    assert!(json_of(&home, "w.yap-workspace").get("zoom").is_none());
    assert_eq!(open.settings().zoom, 120.0);
}

#[test]
fn the_workspace_file_can_t_set_whether_to_check_for_updates() {
    let home = Folder::new();
    let open = open(&home, "{}", Some(("w.yap-workspace", YAP_WORKSPACE)));

    let error = open.change_setting(SettingsScope::Workspace, "checkForUpdates", Some(json!(false))).unwrap_err();

    assert!(matches!(error, SettingsError::YouOnly(_)));
    let view = open.settings_view();
    assert!(view.workspace.unwrap().values.iter().all(|s| s.key != "checkForUpdates"));
}

#[test]
fn under_you_a_key_the_workspace_file_overrides_says_so() {
    let home = Folder::new();
    let open = open(&home, r#"{ "zoom": 120, "defaultAgent": "codex" }"#, Some(("w.code-workspace", CODE_WORKSPACE)));

    let view = open.settings_view();

    let you = &view.you;
    assert!(state(you, "zoom").overridden);
    assert!(!state(you, "defaultAgent").overridden);
    assert!(!state(you, "checkForUpdates").overridden);
    let workspace = view.workspace.unwrap();
    assert_eq!(state(&workspace, "zoom").value, Some(json!(150)));
    // What it doesn't set it shows as yours.
    assert_eq!(state(&workspace, "defaultAgent").value, None);
    assert_eq!(state(&workspace, "defaultAgent").shown, json!("codex"));
}

#[test]
fn a_bad_override_isn_t_one_and_shows_its_problem_in_the_workspace_scope() {
    let home = Folder::new();
    let open =
        open(&home, r#"{ "zoom": 120 }"#, Some(("w.yap-workspace", r#"{ "folders": [{ "path": "a" }], "zoom": 5 }"#)));

    let view = open.settings_view();

    assert!(!state(&view.you, "zoom").overridden);
    let workspace = view.workspace.unwrap();
    assert!(state(&workspace, "zoom").problem.is_some());
    assert_eq!(state(&workspace, "zoom").shown, json!(120));
}

#[test]
fn reset_all_in_a_workspace_removes_only_its_settings() {
    let home = Folder::new();
    let open = open(&home, "{}", Some(("w.code-workspace", CODE_WORKSPACE)));

    open.reset_settings(SettingsScope::Workspace).unwrap();

    assert_eq!(
        json_of(&home, "w.code-workspace"),
        json!({ "folders": [{ "path": "a" }], "settings": { "editor.tabSize": 2, "yap.ignore": ["x"] } })
    );
}

#[test]
fn a_workspace_file_that_isn_t_valid_json_isn_t_written() {
    let home = Folder::new();
    let open = open(&home, "{}", Some(("w.yap-workspace", YAP_WORKSPACE)));
    let broken = r#"{ "folders": [ "#;
    std::fs::write(home.path().join("w.yap-workspace"), broken).unwrap();

    let error = open.change_setting(SettingsScope::Workspace, "zoom", Some(json!(90))).unwrap_err();

    assert!(matches!(error, SettingsError::NotJson { .. }));
    assert_eq!(read(&home, "w.yap-workspace"), broken);
    assert!(open.settings_view().workspace.unwrap().error.is_some());
}

#[test]
fn a_settings_file_that_is_a_link_stays_one() {
    let home = Folder::new();
    home.write("a/file.txt", "a");
    home.write("dotfiles/settings.json", "{}");
    std::fs::create_dir_all(home.path().join("config")).unwrap();
    std::os::unix::fs::symlink(home.path().join("dotfiles/settings.json"), home.path().join(SETTINGS)).unwrap();
    let open = OpenWorkspace::open(&home.path().join("a"), Some(home.path().join(SETTINGS))).unwrap();

    open.change_setting(SettingsScope::You, "zoom", Some(json!(90))).unwrap();

    assert!(std::fs::symlink_metadata(home.path().join(SETTINGS)).unwrap().is_symlink());
    assert_eq!(json_of(&home, "dotfiles/settings.json"), json!({ "zoom": 90 }));
}

#[test]
fn without_a_settings_file_path_a_change_says_so() {
    let home = Folder::new();
    home.write("a/file.txt", "a");
    let open = OpenWorkspace::open(&home.path().join("a"), None).unwrap();

    let error = open.change_setting(SettingsScope::You, "zoom", Some(json!(90))).unwrap_err();

    assert!(matches!(error, SettingsError::NoSettingsFile));
    assert!(open.settings_view().you.error.is_some());
}

#[test]
fn the_installed_fonts_come_from_fc_list_sorted_and_without_repeats() {
    let run = |program: &str, _: &[&str]| {
        (program == "fc-list")
            .then(|| "Fira Code,Fira Code Retina:style=Regular\nMenlo:style=Bold\nFira Code:style=Bold\n\n".to_owned())
    };

    let fonts = installed_fonts(cfg!(target_os = "macos"), run);

    if cfg!(target_os = "macos") {
        assert!(fonts.is_empty());
    } else {
        assert_eq!(fonts, ["Fira Code", "Fira Code Retina", "Menlo"]);
    }
}

#[test]
fn on_macos_the_installed_fonts_come_from_the_font_manager() {
    let run =
        |program: &str, _: &[&str]| (program == "osascript").then(|| "[\"Zapfino\",\"Menlo\",\"Menlo\"]".to_owned());

    let fonts = installed_fonts(true, run);

    assert_eq!(fonts, ["Menlo", "Zapfino"]);
}

#[test]
fn no_fonts_are_listed_when_nothing_can_say() {
    assert!(installed_fonts(false, |_: &str, _: &[&str]| None).is_empty());
}

#[test]
fn two_windows_changing_the_settings_at_once_both_get_their_change() {
    let home = Folder::new();
    let first = open(&home, "{}", None);
    let second = OpenWorkspace::open(&home.path().join("a"), Some(home.path().join(SETTINGS))).unwrap();

    for round in 0..200 {
        first.reset_settings(SettingsScope::You).unwrap();
        let (a, b) = (Arc::clone(&first), Arc::clone(&second));
        let zoom = std::thread::spawn(move || a.change_setting(SettingsScope::You, "zoom", Some(json!(120))).unwrap());
        let size =
            std::thread::spawn(move || b.change_setting(SettingsScope::You, "font.size", Some(json!(15))).unwrap());
        zoom.join().unwrap();
        size.join().unwrap();

        let file = json_of(&home, SETTINGS);
        assert_eq!((file["zoom"].clone(), file["font"]["size"].clone()), (json!(120), json!(15)), "round {round}");
    }
}

#[test]
fn the_view_says_which_theme_is_in_use_and_the_defaults_so_the_page_decides_nothing() {
    let home = Folder::new();
    let open = open(&home, r#"{ "theme": { "mode": "system", "light": "Aura Light" } }"#, None);

    open.set_system_appearance(Appearance::Light);
    let light = open.settings_view();
    open.set_system_appearance(Appearance::Dark);
    let dark = open.settings_view();

    assert_eq!((light.you.theme_in_use.as_str(), dark.you.theme_in_use.as_str()), ("Aura Light", "Aura Dark"));
    assert_eq!((light.default_light.as_str(), light.default_dark.as_str()), ("Aura Light", "Aura Dark"));
}

#[test]
fn it_says_which_plugins_settings_it_ignores_because_a_setting_took_their_name() {
    let home = Folder::new();
    let setting = json!({ "type": "string", "default": "", "title": "T", "description": "D" });
    let manifest = json!({ "name": "zoom", "interface": 1, "settings": { "key": setting } });
    home.write("plugins/zoom/plugin.json", &manifest.to_string());
    home.write("plugins/zoom/index.html", "");
    home.write("plugins/zoom/plugin.js", "");
    let open = open(&home, "{}", None);
    open.use_plugins(Arc::new(Plugins::new(home.path().join("plugins"))));

    let view = open.settings_view();

    assert_eq!(view.notes, ["The Settings of the Plugin zoom are ignored: zoom is a Setting of yap's."]);
    assert!(view.settings.iter().all(|s| s.key != "zoom.key"));
}
