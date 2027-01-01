//! Seam A: a Plugin's settings (ADR 0020), in-process: what `plugin.json` may declare, which names a
//! Plugin can't take, what the Settings Card shows and writes of them, and how its Cards hear them.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Value, json};
use yap_core::{OpenWorkspace, PluginError, Plugins, ScopeView, SettingState, SettingsError, SettingsScope, WindowId};

mod common;

use common::Folder;
use common::session::wait_for;

/// The declarations of the `issues` Plugin, as its `plugin.json` holds them.
fn declared() -> Value {
    json!({
        "forges": {
            "type": { "map": { "enum": ["github", "gitlab"] } },
            "default": {},
            "title": "Forges",
            "description": "Whether a host is GitHub or GitLab."
        },
        "limit": { "type": "number", "default": 30, "title": "Limit", "description": "How many to list." },
        "token": {
            "type": "string", "default": "", "title": "Token", "description": "Yours alone.", "scope": "you"
        }
    })
}

/// Writes a Plugin `name` declaring `settings` into the folder `at` of `home`.
fn write_plugin(home: &Folder, at: &str, name: &str, settings: &Value) -> PathBuf {
    let manifest = json!({ "name": name, "interface": 1, "settings": settings });
    home.write(&format!("{at}/plugin.json"), &manifest.to_string());
    home.write(&format!("{at}/index.html"), "");
    home.write(&format!("{at}/plugin.js"), "");
    home.path().join(at)
}

/// The Plugins of `home`, with the Plugin `issues` installed.
fn with_issues(home: &Folder) -> Arc<Plugins> {
    let plugins = Plugins::new(home.path().join("plugins"));
    plugins.install(&write_plugin(home, "source/issues", "issues", &declared()), |_| true).unwrap();
    Arc::new(plugins)
}

#[test]
fn an_installed_plugin_keeps_the_settings_it_declares() {
    let home = Folder::new();

    let plugin = with_issues(&home).load("issues").unwrap();

    let keys: Vec<&str> = plugin.settings().iter().map(|s| s.key.as_str()).collect();
    assert_eq!(keys, ["forges", "limit", "token"]);
    assert!(plugin.settings()[2].you_only);
}

#[test]
fn a_bad_declaration_makes_the_plugin_one_that_cant_be_opened() {
    let cases = [
        (json!({ "type": "colour", "default": "", "title": "T", "description": "D" }), "colour"),
        (json!({ "type": "number", "default": "ten", "title": "T", "description": "D" }), "default"),
        (json!({ "type": { "enum": ["a"] }, "default": "b", "title": "T", "description": "D" }), "default"),
        (json!({ "type": { "enum": [] }, "default": "", "title": "T", "description": "D" }), "enum"),
        (json!({ "type": { "map": "number" }, "default": { "a": "b" }, "title": "T", "description": "D" }), "default"),
        (json!({ "type": { "map": { "map": "string" } }, "default": {}, "title": "T", "description": "D" }), "map"),
        (json!({ "type": "string", "default": "", "description": "D" }), "title"),
        (json!({ "type": "string", "default": "", "title": "T", "description": "D", "scope": "all" }), "all"),
    ];
    for (setting, said) in cases {
        let home = Folder::new();
        write_plugin(&home, "plugins/broken", "broken", &json!({ "key": setting }));
        let plugins = Plugins::new(home.path().join("plugins"));

        let listed = plugins.list();

        let problem = listed[0].problem.as_deref().unwrap_or_else(|| panic!("no problem with {setting}"));
        assert!(problem.contains(said), "{setting}: {problem}");
    }
}

#[test]
fn a_setting_whose_key_could_not_be_told_from_its_plugins_name_is_refused() {
    let home = Folder::new();
    let setting = json!({ "type": "string", "default": "", "title": "T", "description": "D" });
    write_plugin(&home, "plugins/broken", "broken", &json!({ "a.b": setting }));

    let listed = Plugins::new(home.path().join("plugins")).list();

    assert!(listed[0].problem.as_deref().unwrap().contains("a.b"));
}

#[test]
fn a_plugin_named_as_a_top_level_key_of_the_files_cant_be_installed() {
    for name in ["font", "zoom", "theme", "folders", "environment", "ignore"] {
        let home = Folder::new();
        let plugins = Plugins::new(home.path().join("plugins"));

        let refused = plugins.install(&write_plugin(&home, "source", name, &json!({})), |_| true);

        assert!(matches!(refused, Err(PluginError::SettingKey(said)) if said == name), "{name}");
        assert!(plugins.list().is_empty(), "{name}");
    }
}

#[test]
fn an_installed_plugin_whose_name_a_setting_took_is_listed_with_its_settings_ignored() {
    let home = Folder::new();
    write_plugin(&home, "plugins/zoom", "zoom", &declared());

    let listed = Plugins::new(home.path().join("plugins")).list();

    assert_eq!(listed[0].problem, None);
    assert!(listed[0].settings_ignored);
}

const SETTINGS: &str = "config/settings.json";
const WORKSPACE: &str = r#"{ "folders": [{ "path": "a" }] }"#;

/// A window with the Plugin `issues` installed: a Workspace file `name` holding `workspace`, and your
/// settings file holding `settings`.
struct Window {
    home: Folder,
    plugins: Arc<Plugins>,
    open: Arc<OpenWorkspace>,
    workspace: &'static str,
}

impl Window {
    fn new(settings: &str, workspace: &str) -> Self {
        Self::of("w.yap-workspace", settings, workspace)
    }

    fn of(name: &'static str, settings: &str, workspace: &str) -> Self {
        let home = Folder::new();
        home.write("a/file.txt", "a");
        home.write(SETTINGS, settings);
        home.write(name, workspace);
        let plugins = with_issues(&home);
        let open = OpenWorkspace::open(&home.path().join(name), Some(home.path().join(SETTINGS))).unwrap();
        open.use_plugins(Arc::clone(&plugins));
        Self { home, plugins, open, workspace: name }
    }

    fn json(&self, path: &str) -> Value {
        serde_json::from_str(&std::fs::read_to_string(self.home.path().join(path)).unwrap()).unwrap()
    }

    fn you(&self, key: &str) -> SettingState {
        state(&self.open.settings_view().you, key).clone()
    }

    fn in_workspace(&self, key: &str) -> SettingState {
        state(self.open.settings_view().workspace.as_ref().unwrap(), key).clone()
    }

    fn set(&self, scope: SettingsScope, key: &str, value: Value) -> Result<(), SettingsError> {
        self.open.change_setting(scope, key, Some(value))
    }
}

fn state<'a>(scope: &'a ScopeView, key: &str) -> &'a SettingState {
    scope.values.iter().find(|s| s.key == key).unwrap_or_else(|| panic!("no setting {key}"))
}

#[test]
fn the_settings_card_lists_a_plugins_settings_after_yaps_own() {
    let window = Window::new("{}", WORKSPACE);

    let view = window.open.settings_view();

    let keys: Vec<&str> = view.settings.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(keys[5..], ["checkForUpdates", "issues.forges", "issues.limit", "issues.token"]);
    let forges = serde_json::to_value(&view.settings[6]).unwrap();
    assert_eq!(
        forges,
        json!({
            "key": "issues.forges",
            "title": "Forges",
            "description": "Whether a host is GitHub or GitLab.",
            "type": { "map": { "enum": ["github", "gitlab"] } },
            "default": {},
            "you_only": false
        })
    );
    assert!(view.settings[8].you_only);
    assert!(view.workspace.unwrap().values.iter().all(|s| s.key != "issues.token"));
}

#[test]
fn a_setting_whose_plugin_isnt_installed_isnt_shown() {
    let window = Window::new(r#"{ "gone": { "a": 1 } }"#, WORKSPACE);
    window.plugins.uninstall("issues").unwrap();

    let view = window.open.settings_view();

    assert_eq!(view.settings.len(), 6);
}

#[test]
fn each_scope_says_what_its_file_sets_of_a_plugins_settings() {
    let window = Window::new(
        r#"{ "issues": { "limit": 10, "forges": { "git.acme.dev": "gitlab" } } }"#,
        r#"{ "folders": [{ "path": "a" }], "issues": { "limit": 5 } }"#,
    );

    let (limit, forges) = (window.you("issues.limit"), window.in_workspace("issues.forges"));

    assert_eq!((limit.value, limit.shown, limit.overridden), (Some(json!(10)), json!(10), true));
    assert_eq!(window.in_workspace("issues.limit").shown, json!(5));
    assert_eq!((forges.value, forges.shown), (None, json!({ "git.acme.dev": "gitlab" })));
}

#[test]
fn a_bad_value_of_a_plugins_setting_shows_next_to_its_key_and_the_default_stays() {
    let window = Window::new(r#"{ "issues": { "forges": { "git.acme.dev": "gitea" } } }"#, WORKSPACE);

    let forges = window.you("issues.forges");

    assert_eq!(forges.shown, json!({}));
    assert!(forges.problem.unwrap().starts_with("issues.forges should be an object whose values are each one of"));
    assert_eq!(window.you("issues.limit").problem, None);
}

#[test]
fn a_plugins_settings_that_arent_an_object_are_said_for_each_of_them() {
    let window = Window::new(r#"{ "issues": 5 }"#, WORKSPACE);

    let problem = window.you("issues.limit").problem;

    assert_eq!(problem.as_deref(), Some("issues should be an object, not 5"));
}

#[test]
fn a_change_of_a_plugins_setting_is_written_under_its_name() {
    let window = Window::new(r#"{ "zoom": 110 }"#, WORKSPACE);

    window.set(SettingsScope::You, "issues.forges", json!({ "git.acme.dev": "gitlab" })).unwrap();

    assert_eq!(window.json(SETTINGS), json!({ "zoom": 110, "issues": { "forges": { "git.acme.dev": "gitlab" } } }));
}

#[test]
fn a_plugins_setting_set_back_to_its_default_leaves_your_file() {
    let window = Window::new(r#"{ "issues": { "limit": 10 } }"#, WORKSPACE);

    window.set(SettingsScope::You, "issues.limit", json!(30)).unwrap();

    assert_eq!(window.json(SETTINGS), json!({}));
}

#[test]
fn a_workspace_change_goes_under_yap_dot_in_a_code_workspace() {
    let window = Window::of("w.code-workspace", "{}", WORKSPACE);

    window.set(SettingsScope::Workspace, "issues.limit", json!(5)).unwrap();

    assert_eq!(window.json("w.code-workspace")["settings"], json!({ "yap.issues": { "limit": 5 } }));
    assert_eq!(window.in_workspace("issues.limit").value, Some(json!(5)));
}

#[test]
fn a_change_a_plugins_setting_cant_take_is_refused() {
    let window = Window::new("{}", WORKSPACE);

    let bad = window.set(SettingsScope::You, "issues.limit", json!("ten"));
    let yours = window.set(SettingsScope::Workspace, "issues.token", json!("t"));
    let unknown = window.set(SettingsScope::You, "issues.nope", json!(1));

    assert!(matches!(bad, Err(SettingsError::Rejected(why)) if why == "issues.limit should be a number, not \"ten\""));
    assert!(matches!(yours, Err(SettingsError::YouOnly(_))));
    assert!(matches!(unknown, Err(SettingsError::Unknown(_))));
}

#[test]
fn reset_all_removes_a_plugins_settings_from_a_workspace_file_too() {
    let window = Window::new(
        "{}",
        r#"{ "folders": [{ "path": "a" }], "ignore": ["x"], "issues": { "limit": 5, "old": 1 }, "gone": { "a": 1 } }"#,
    );

    window.open.reset_settings(SettingsScope::Workspace).unwrap();

    let file = window.json(window.workspace);
    assert_eq!(
        file,
        json!({ "folders": [{ "path": "a" }], "ignore": ["x"], "issues": { "old": 1 }, "gone": { "a": 1 } })
    );
}

#[test]
fn saving_the_workspace_as_another_file_keeps_the_plugins_settings() {
    let window = Window::new("{}", r#"{ "folders": [{ "path": "a" }], "issues": { "limit": 5 } }"#);

    window.open.save(&window.home.path().join("b.code-workspace"), false).unwrap();

    assert_eq!(window.json("b.code-workspace")["settings"], json!({ "yap.issues": { "limit": 5 } }));
}

const CARD_WINDOW: WindowId = WindowId(1);

/// A Card of `issues`, reinstalled with a Backend that only keeps what it reads, opened in `window`
/// as the app opens one: told its settings, then its Workspace, then started.
fn open_card(window: &Window) -> (u64, Option<Value>) {
    let source = window.home.path().join("source/issues");
    let manifest = json!({
        "name": "issues", "interface": 1, "settings": declared(), "backend": ["sh", "-c", "exec cat > received"]
    });
    window.home.write("source/issues/plugin.json", &manifest.to_string());
    window.plugins.install(&source, |_| true).unwrap();
    let plugin = window.plugins.load("issues").unwrap();
    let (id, _) = window.plugins.open_card(CARD_WINDOW, false, &plugin, json!("in"));
    let heard = window.plugins.tell_settings(CARD_WINDOW, id, &window.open);
    window.plugins.tell_workspace(CARD_WINDOW, id, &window.open.workspace());
    assert_eq!(window.plugins.tell_settings(CARD_WINDOW, id, &window.open), None, "said once");
    window.plugins.card_ready(id);
    (id, heard)
}

/// The lines the Card's Backend read, once it has read `count`.
fn received(window: &Window, count: usize) -> Vec<Value> {
    let read = || std::fs::read_to_string(window.home.path().join("plugins/issues/received")).unwrap_or_default();
    wait_for(|| read().lines().count() >= count, || format!("the Backend read only: {}", read()));
    read().lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

#[test]
fn a_card_hears_its_plugins_settings_as_they_apply_in_its_window() {
    let window = Window::new(
        r#"{ "issues": { "limit": 10, "token": "mine", "forges": { "a": "github" } } }"#,
        r#"{ "folders": [{ "path": "a" }], "issues": { "forges": { "b": "gitlab" }, "token": "theirs", "limit": "x" } }"#,
    );

    let (_, frontend) = open_card(&window);

    // The Workspace file over yours over the defaults; not its bad `limit`, nor its say on `token`.
    let resolved = json!({ "forges": { "b": "gitlab" }, "limit": 10, "token": "mine" });
    assert_eq!(frontend, Some(resolved.clone()));
    assert_eq!(received(&window, 4)[3], json!({ "from": "settings", "message": resolved }));
}

#[test]
fn a_backend_reads_its_settings_after_the_workspace_line_and_again_when_one_changes() {
    let window = Window::new("{}", WORKSPACE);
    let (id, _) = open_card(&window);

    window.set(SettingsScope::You, "issues.limit", json!(5)).unwrap();
    let changed = window.plugins.tell_all_settings(CARD_WINDOW, &window.open);

    let after = json!({ "forges": {}, "limit": 5, "token": "" });
    assert_eq!(changed, [(id, after.clone())]);
    let lines = received(&window, 5);
    let froms: Vec<&str> = lines.iter().map(|line| line["from"].as_str().unwrap()).collect();
    assert_eq!(froms, ["input", "waiting", "workspace", "settings", "settings"]);
    assert_eq!(lines[4]["message"], after);
}

#[test]
fn a_change_that_isnt_the_plugins_tells_its_card_nothing() {
    let window = Window::new("{}", WORKSPACE);
    open_card(&window);

    window.set(SettingsScope::You, "zoom", json!(110)).unwrap();

    assert_eq!(window.plugins.tell_all_settings(CARD_WINDOW, &window.open), []);
}

#[test]
fn a_card_of_a_plugin_that_declares_no_settings_hears_none() {
    let window = Window::new("{}", WORKSPACE);
    let plain = write_plugin(&window.home, "source/plain", "plain", &json!({}));
    window.plugins.install(&plain, |_| true).unwrap();
    let plugin = window.plugins.load("plain").unwrap();
    let (id, _) = window.plugins.open_card(CARD_WINDOW, false, &plugin, Value::Null);

    assert_eq!(window.plugins.tell_settings(CARD_WINDOW, id, &window.open), None);
}
