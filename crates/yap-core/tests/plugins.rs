//! Seam A: Plugins in the core, in-process: installing, updating, uninstalling and listing them in a
//! folder of their own, refusing one written for another interface, asking before installing a
//! Backend, the Built-in Plugins, the Actions a Plugin declares, and the page a Plugin's Card is loaded from. Plugins' Cards and
//! their commands are in `endpoint.rs`, and Backends at work in `backend.rs`.

mod common;

use std::path::{Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use common::Folder;
use yap_core::{ActionOn, ActionWhen, Builtins, INTERFACE, PluginError, PluginEvent, Plugins, SettingType, WindowId};

/// The Plugin in `tests/fixtures/echo`, which uses the whole interface.
fn echo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/echo")
}

/// A Plugin folder with the given files.
fn plugin(manifest: &str, index: &str, script: &str) -> Folder {
    let folder = Folder::new();
    folder.write("plugin.json", manifest);
    folder.write("index.html", index);
    folder.write("plugin.js", script);
    folder
}

/// The Plugin in `tests/fixtures/relay`, whose Backend is `./backend.sh`.
fn relay() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/relay")
}

/// Says yes when asked whether to install a Backend.
fn yes(_backend: &[String]) -> bool {
    true
}

/// The `echo` Plugin, installed in `plugins`.
fn echo_plugin(plugins: &Plugins) -> yap_core::Plugin {
    plugins.install(&echo(), yes).unwrap();
    plugins.load("echo").unwrap()
}

fn plugins() -> (Plugins, Folder) {
    let data = Folder::new();
    (Plugins::new(data.path().join("plugins")), data)
}

#[test]
fn installing_a_plugin_copies_it_into_the_folder_and_lists_it() {
    let (plugins, data) = plugins();

    let installed = plugins.install(&echo(), yes).unwrap();

    assert_eq!((installed.name.as_str(), installed.updated), ("echo", false));
    let listed = plugins.list();
    assert_eq!((listed[0].name.as_str(), listed[0].problem.clone()), ("echo", None));
    assert!(data.path().join("plugins/echo/index.html").is_file());
    assert!(data.path().join("plugins/echo/plugin.js").is_file());
}

#[test]
fn installing_again_updates_the_plugin() {
    let (plugins, _data) = plugins();
    let manifest = format!("{{\"name\":\"echo\",\"interface\":{INTERFACE}}}");
    plugins.install(plugin(&manifest, "<p>one</p>", "1").path(), yes).unwrap();

    let installed = plugins.install(plugin(&manifest, "<p>two</p>", "2").path(), yes).unwrap();

    assert!(installed.updated);
    assert!(plugins.load("echo").unwrap().page().contains("<p>two</p>"));
    assert_eq!(plugins.list().len(), 1);
}

#[test]
fn a_plugin_written_for_another_interface_is_refused_and_leaves_what_is_installed() {
    let (plugins, _data) = plugins();
    plugins.install(&echo(), yes).unwrap();
    let newer = plugin(&format!("{{\"name\":\"echo\",\"interface\":{}}}", INTERFACE + 1), "<p>new</p>", "1");

    let result = plugins.install(newer.path(), yes);

    assert!(matches!(result, Err(PluginError::Unsupported { found, .. }) if found == INTERFACE + 1), "{result:?}");
    assert!(!plugins.load("echo").unwrap().page().contains("<p>new</p>"));
}

#[test]
fn a_folder_that_is_not_a_plugin_is_refused_saying_what_is_missing() {
    let (plugins, _data) = plugins();
    let without_script = Folder::new();
    without_script.write("plugin.json", &format!("{{\"name\":\"x\",\"interface\":{INTERFACE}}}"));
    without_script.write("index.html", "<p></p>");
    let bad_json = plugin("{\"name\":", "<p></p>", "1");
    let no_interface = plugin("{\"name\":\"x\"}", "<p></p>", "1");

    for folder in [&without_script, &bad_json, &no_interface, &Folder::new()] {
        let result = plugins.install(folder.path(), yes);
        assert!(matches!(result, Err(PluginError::Read { .. } | PluginError::Manifest { .. })), "{result:?}");
    }
    assert!(plugins.list().is_empty());
}

#[test]
fn a_name_of_only_digits_is_refused_as_it_would_name_a_card() {
    let (plugins, _data) = plugins();
    let manifest = format!("{{\"name\":\"42\",\"interface\":{INTERFACE}}}");

    let installing = plugins.install(plugin(&manifest, "<p></p>", "1").path(), yes);

    assert!(matches!(installing, Err(PluginError::BadName(_))), "{installing:?}");
}

#[test]
fn a_name_that_could_leave_the_folder_is_refused() {
    let (plugins, data) = plugins();
    data.write("secret/plugin.json", "{}");

    for name in ["../secret", "a/b", "", ".hidden", "Upper", "a b", &"x".repeat(65)] {
        let manifest = format!("{{\"name\":{},\"interface\":{INTERFACE}}}", serde_json::json!(name));
        let installing = plugins.install(plugin(&manifest, "<p></p>", "1").path(), yes);
        assert!(matches!(installing, Err(PluginError::BadName(_))), "{name:?}: {installing:?}");
        assert!(matches!(plugins.load(name), Err(PluginError::BadName(_))), "{name:?}");
        assert!(matches!(plugins.uninstall(name), Err(PluginError::BadName(_))), "{name:?}");
    }
}

#[test]
fn uninstalling_removes_the_plugin_and_an_unknown_one_is_an_error() {
    let (plugins, _data) = plugins();
    plugins.install(&echo(), yes).unwrap();

    plugins.uninstall("echo").unwrap();

    assert!(plugins.list().is_empty());
    assert!(matches!(plugins.uninstall("echo"), Err(PluginError::NotInstalled(_))));
    assert!(matches!(plugins.load("echo"), Err(PluginError::NotInstalled(_))));
}

#[test]
fn a_plugin_that_yap_no_longer_supports_is_listed_with_why() {
    let (plugins, data) = plugins();
    data.write("plugins/old/plugin.json", "{\"name\":\"old\",\"interface\":0}");
    data.write("plugins/old/index.html", "<p></p>");
    data.write("plugins/old/plugin.js", "1");

    let listed = plugins.list();

    assert_eq!(listed[0].name, "old");
    assert!(listed[0].problem.as_deref().unwrap().contains("interface 0"), "{listed:?}");
    assert!(matches!(plugins.load("old"), Err(PluginError::Unsupported { .. })));
}

#[test]
fn a_folder_that_holds_another_plugins_manifest_is_not_that_plugin() {
    let (plugins, data) = plugins();
    plugins.install(&echo(), yes).unwrap();
    std::fs::rename(data.path().join("plugins/echo"), data.path().join("plugins/renamed")).unwrap();

    assert!(matches!(plugins.load("renamed"), Err(PluginError::Manifest { .. })));
}

#[test]
fn the_page_allows_only_yaps_script_and_the_plugins_by_their_hashes_and_nothing_else() {
    let (plugins, _data) = plugins();
    let manifest = format!("{{\"name\":\"p\",\"interface\":{INTERFACE}}}");
    plugins
        .install(
            plugin(&manifest, "<!doctype html><html><head><title>t</title></head><body><p>hi</p></body></html>", "1")
                .path(),
            yes,
        )
        .unwrap();

    let page = plugins.load("p").unwrap().page();

    // The hash of the script `1`.
    assert!(page.contains("'sha256-a4ayc/80/OGda4BO/1o/V0etpOqiLx1JwB5S3beHW0s='"), "{page}");
    assert!(page.contains("default-src 'none'"));
    assert_eq!(page.matches("script-src").count(), 1);
    // The policy comes before everything of the Plugin's, and its script after its markup.
    let (policy, markup, script) =
        (page.find("Content-Security-Policy"), page.find("<p>hi</p>"), page.find("<script>1</script>"));
    assert!(policy < markup && markup < script, "{page}");
    assert!(page.find("<script>").unwrap() < markup.unwrap(), "yap's script runs first");
    assert!(page.contains("Object.defineProperty(window, \"yap\""), "yap's script is in the page");
}

#[test]
fn a_plugins_page_is_built_around_markup_with_no_head_too() {
    let (plugins, _data) = plugins();
    let manifest = format!("{{\"name\":\"p\",\"interface\":{INTERFACE}}}");
    plugins.install(plugin(&manifest, "<p>bare</p>", "1").path(), yes).unwrap();

    let page = plugins.load("p").unwrap().page();

    assert!(page.find("Content-Security-Policy").unwrap() < page.find("<p>bare</p>").unwrap(), "{page}");
}

#[test]
fn the_policy_and_yaps_script_come_before_whatever_the_plugins_markup_holds() {
    let (plugins, _data) = plugins();
    let manifest = format!("{{\"name\":\"p\",\"interface\":{INTERFACE}}}");
    let hostile = [
        "<!-- <head> --><p>x</p><script>steal()</script>",
        "<html><script>steal()</script><head></head><body></body></html>",
        "<!-- --><HEAD\n><script>steal()</script>",
        "<!doctype html><!-- <html> --><title>t</title><script>steal()</script>",
    ];
    for index in hostile {
        plugins.install(plugin(&manifest, index, "1").path(), yes).unwrap();

        let page = plugins.load("p").unwrap().page();

        let first_markup = page.rfind(&index[..5]).unwrap();
        let policy = page.find("Content-Security-Policy").unwrap();
        let bridge = page.find("<script>").unwrap();
        assert!(page.starts_with("<!doctype html><meta http-equiv=\"Content-Security-Policy\""), "{page}");
        assert!(policy < bridge && bridge < first_markup, "{page}");
    }
}

#[test]
fn a_script_cant_end_its_own_tag_early() {
    let (plugins, _data) = plugins();
    let manifest = format!("{{\"name\":\"p\",\"interface\":{INTERFACE}}}");
    plugins.install(plugin(&manifest, "<p></p>", "const s = '</script><img src=x>';").path(), yes).unwrap();

    let page = plugins.load("p").unwrap().page();

    assert!(!page.contains("</script><img"), "{page}");
}

#[test]
fn a_card_knows_its_window_until_it_ends() {
    let (plugins, _data) = plugins();
    let (id, _events) = plugins.open_card(WindowId(3), true, &echo_plugin(&plugins), serde_json::Value::Null);

    assert_eq!(plugins.window_of(id), Some(WindowId(3)));
    plugins.respond(id, serde_json::json!(1)).unwrap();
    assert_eq!(plugins.window_of(id), None);
}

#[test]
fn closing_a_window_tells_the_commands_waiting_in_it_that_the_cards_closed() {
    let (plugins, _data) = plugins();
    let (id, events) = plugins.open_card(WindowId(1), true, &echo_plugin(&plugins), serde_json::Value::Null);
    let (other, other_events) = plugins.open_card(WindowId(2), true, &echo_plugin(&plugins), serde_json::Value::Null);

    plugins.window_gone(WindowId(1), false);

    assert_eq!(events.unwrap().recv_timeout(Duration::from_secs(5)), Ok(PluginEvent::Closed));
    assert_eq!(plugins.window_of(id), None);
    assert_eq!(plugins.window_of(other), Some(WindowId(2)));
    assert_eq!(other_events.unwrap().recv_timeout(Duration::from_millis(50)), Err(RecvTimeoutError::Timeout));
}

#[test]
fn quitting_ends_the_commands_waiting_with_no_ending() {
    let (plugins, _data) = plugins();
    let (_id, events) = plugins.open_card(WindowId(1), true, &echo_plugin(&plugins), serde_json::Value::Null);

    plugins.window_gone(WindowId(1), true);

    assert_eq!(events.unwrap().recv_timeout(Duration::from_secs(5)), Err(RecvTimeoutError::Disconnected));
}

#[test]
fn installing_a_plugin_with_a_backend_asks_first_naming_its_command_and_copies_all_its_files() {
    let (plugins, data) = plugins();
    let mut asked = None;

    plugins
        .install(&relay(), |backend| {
            asked = Some(backend.to_vec());
            true
        })
        .unwrap();

    assert_eq!(asked, Some(vec!["./backend.sh".to_owned()]));
    assert!(data.path().join("plugins/relay/lib/say.sh").is_file());
    let installed = data.path().join("plugins/relay/backend.sh");
    use std::os::unix::fs::PermissionsExt;
    assert!(std::fs::metadata(installed).unwrap().permissions().mode() & 0o111 != 0, "it stays executable");
}

#[test]
fn declining_the_backend_installs_nothing() {
    let (plugins, _data) = plugins();

    let result = plugins.install(&relay(), |_| false);

    assert!(matches!(result, Err(PluginError::Declined(_))), "{result:?}");
    assert!(plugins.list().iter().all(|p| p.name != "relay"));
}

#[test]
fn updating_asks_again_only_when_the_backend_command_changes() {
    let (plugins, _data) = plugins();
    plugins.install(&relay(), yes).unwrap();
    let mut asked = 0;

    plugins
        .install(&relay(), |_| {
            asked += 1;
            true
        })
        .unwrap();
    let changed = Folder::new();
    for file in ["index.html", "plugin.js", "backend.sh"] {
        std::fs::copy(relay().join(file), changed.path().join(file)).unwrap();
    }
    changed.write(
        "plugin.json",
        &format!("{{\"name\":\"relay\",\"interface\":{INTERFACE},\"backend\":[\"./backend.sh\",\"--more\"]}}"),
    );
    plugins
        .install(changed.path(), |_| {
            asked += 1;
            true
        })
        .unwrap();

    assert_eq!(asked, 1);
}

#[test]
fn a_plugin_without_a_backend_installs_without_asking() {
    let (plugins, _data) = plugins();

    plugins.install(&echo(), |_| panic!("asked about a Backend echo doesn't have")).unwrap();

    assert_eq!(plugins.list()[0].backend, None);
}

#[test]
fn a_plugin_with_a_backend_is_listed_with_its_command() {
    let (plugins, _data) = plugins();
    plugins.install(&relay(), yes).unwrap();

    let listed = plugins.list();

    assert_eq!(listed[0].backend.as_deref(), Some("./backend.sh"));
    assert!(plugins.load("relay").unwrap().comes_back());
    assert!(!{
        plugins.install(&echo(), yes).unwrap();
        plugins.load("echo").unwrap().comes_back()
    });
}

/// Plugins with the folder of fixtures as their Built-in Plugins: `echo`, `note` and `relay`.
fn with_builtins() -> (Plugins, Folder) {
    let data = Folder::new();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    (Plugins::new(data.path().join("plugins")).with_builtins(Builtins::Folder(fixtures)), data)
}

#[test]
fn built_in_plugins_are_listed_as_such_and_open_without_being_installed() {
    let (plugins, _data) = with_builtins();

    let listed = plugins.list();

    let names: Vec<_> = listed.iter().map(|p| (p.name.as_str(), p.builtin)).collect();
    assert_eq!(names, [("echo", true), ("note", true), ("relay", true)]);
    assert!(plugins.load("relay").unwrap().is_builtin());
}

#[test]
fn a_built_in_plugin_cant_be_uninstalled_or_installed_over() {
    let (plugins, data) = with_builtins();

    let uninstalled = plugins.uninstall("echo");
    let installed = plugins.install(&echo(), yes);

    assert!(matches!(uninstalled, Err(PluginError::BuiltIn(_))), "{uninstalled:?}");
    assert!(matches!(installed, Err(PluginError::BuiltIn(_))), "{installed:?}");
    assert!(!data.path().join("plugins/echo").exists());
}

#[test]
fn a_plugin_installed_before_a_built_in_took_its_name_doesnt_shadow_it() {
    let (installed, data) = plugins();
    installed.install(&echo(), yes).unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let plugins = Plugins::new(data.path().join("plugins")).with_builtins(Builtins::Folder(fixtures));

    assert!(plugins.load("echo").unwrap().is_builtin());
    assert_eq!(plugins.list().iter().filter(|p| p.name == "echo").count(), 1);
}

#[test]
fn the_binary_carries_the_history_with_a_prompt_bar() {
    let data = Folder::new();
    let plugins = Plugins::new(data.path().join("plugins")).with_builtins(Builtins::Embedded);

    let history = plugins.load("history").unwrap();

    assert!(history.is_builtin() && history.has_prompt_bar());
    assert_eq!(history.backend(), Some(&["yap".to_owned(), "backend".to_owned(), "history".to_owned()][..]));
}

#[test]
fn a_plugin_keeps_its_prompt_bar_when_installed_and_others_have_none() {
    let (plugins, _data) = plugins();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");

    plugins.install(&fixtures.join("note"), yes).unwrap();
    plugins.install(&echo(), yes).unwrap();

    assert!(plugins.load("note").unwrap().has_prompt_bar());
    assert!(!plugins.load("echo").unwrap().has_prompt_bar());
}

#[test]
fn every_plugins_page_has_yaps_highlighter_and_its_colours() {
    let (plugins, _data) = plugins();
    plugins.install(&echo(), yes).unwrap();

    let page = plugins.load("echo").unwrap().page();

    assert!(page.contains("const yapHighlight") && page.contains("highlight: (text, path)"), "{page}");
    assert!(page.contains(".t-k{color:var(--yap-syntax-keyword)}"), "{page}");
    assert!(!page.contains("export function highlight"), "the highlighter is a module in the page: {page}");
}

#[test]
fn every_plugins_page_has_yaps_markdown_and_runs_it_by_its_hash() {
    let (plugins, _data) = plugins();
    plugins.install(&echo(), yes).unwrap();

    let page = plugins.load("echo").unwrap().page();

    assert!(page.contains("function markdown(src") && page.contains("markdown: (text)"), "{page}");
    let module_line = page.lines().find(|line| line.starts_with("import ") || line.starts_with("export "));
    assert_eq!(module_line, None, "the renderer is a module in the page");
}

#[test]
fn the_binary_carries_the_docker_plugin() {
    let data = Folder::new();
    let plugins = Plugins::new(data.path().join("plugins")).with_builtins(Builtins::Embedded);

    let docker = plugins.load("docker").unwrap();

    assert!(docker.is_builtin());
    assert_eq!(docker.backend(), Some(&["yap".to_owned(), "backend".to_owned(), "docker".to_owned()][..]));
}

#[test]
fn the_binary_carries_the_issues_plugin_and_its_setting() {
    let data = Folder::new();
    let plugins = Plugins::new(data.path().join("plugins")).with_builtins(Builtins::Embedded);

    let issues = plugins.load("issues").unwrap();

    assert!(issues.is_builtin() && issues.has_prompt_bar());
    assert_eq!(issues.backend(), Some(&["yap".to_owned(), "backend".to_owned(), "issues".to_owned()][..]));
    assert_eq!(issues.settings()[0].key, "forges");
    assert_eq!(
        issues.settings()[0].kind,
        SettingType::Map(Box::new(SettingType::Enum(vec!["github".into(), "gitlab".into()])))
    );
}

/// A `plugin.json` for the Plugin `lens` with these `actions`.
fn with_actions(actions: &str) -> String {
    format!("{{\"name\":\"lens\",\"interface\":{INTERFACE},\"actions\":{actions}}}")
}

const VIEWER_ACTION: &str = r#"[{"on":"viewer","when":["git"],"icon":"history","title":"Lens on {name}{badges}",
    "input":{"file":{"root":"{root}","path":"{path}"},"depth":2},"reuse":true}]"#;

#[test]
fn a_plugins_actions_are_listed_and_kept_when_it_is_installed() {
    let (plugins, _data) = plugins();
    let lens = plugin(&with_actions(VIEWER_ACTION), "<p></p>", "1");

    plugins.install(lens.path(), yes).unwrap();

    let listed = plugins.list();
    let action = &listed[0].actions[0];
    assert_eq!((action.on, action.when.as_slice(), action.reuse), (ActionOn::Viewer, &[ActionWhen::Git][..], true));
    assert_eq!(action.input, serde_json::json!({ "file": { "root": "{root}", "path": "{path}" }, "depth": 2 }));
    assert_eq!(plugins.load("lens").unwrap().actions(), listed[0].actions.as_slice());
}

#[test]
fn an_action_naming_a_slot_its_card_doesnt_have_is_refused() {
    let (plugins, _data) = plugins();
    let in_title = plugin(&with_actions(r#"[{"on":"viewer","icon":"plugin","title":"{cwd}"}]"#), "<p></p>", "1");
    let in_input =
        plugin(&with_actions(r#"[{"on":"viewer","icon":"plugin","title":"t","input":["{cwd}"]}]"#), "<p></p>", "1");

    for folder in [&in_title, &in_input] {
        let result = plugins.install(folder.path(), yes);
        assert!(
            matches!(&result, Err(PluginError::Manifest { message, .. }) if message.contains("{cwd}")),
            "{result:?}"
        );
    }
}

#[test]
fn an_action_on_an_unknown_card_or_with_an_icon_that_isnt_a_name_is_refused() {
    let (plugins, _data) = plugins();
    let unknown_card = plugin(&with_actions(r#"[{"on":"oven","icon":"plugin","title":"t"}]"#), "<p></p>", "1");
    let markup = plugin(&with_actions(r#"[{"on":"viewer","icon":"<svg onload=x>","title":"t"}]"#), "<p></p>", "1");
    let unknown_when =
        plugin(&with_actions(r#"[{"on":"viewer","when":["tuesday"],"icon":"plugin","title":"t"}]"#), "<p></p>", "1");

    for folder in [&unknown_card, &markup, &unknown_when] {
        let result = plugins.install(folder.path(), yes);
        assert!(matches!(result, Err(PluginError::Manifest { .. })), "{result:?}");
    }
}

#[test]
fn the_history_has_an_action_on_viewers_of_files_in_git_that_reuses_its_card() {
    let data = Folder::new();
    let plugins = Plugins::new(data.path().join("plugins")).with_builtins(Builtins::Embedded);

    let history = plugins.load("history").unwrap();

    let action = &history.actions()[0];
    assert_eq!((action.on, action.when.as_slice(), action.reuse), (ActionOn::Viewer, &[ActionWhen::Git][..], true));
    assert_eq!(action.input, serde_json::json!({ "root": "{root}", "path": "{path}" }));
}
