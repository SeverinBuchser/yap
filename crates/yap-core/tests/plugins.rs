//! Seam A: Plugins in the core, in-process: installing, updating, uninstalling and listing them in a
//! folder of their own, refusing one written for another interface, and the page a Plugin's Card is
//! loaded from. Plugins' Cards and their commands are in `endpoint.rs`.

mod common;

use std::path::{Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use common::Folder;
use yap_core::{INTERFACE, PluginError, PluginEvent, Plugins, WindowId};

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

fn plugins() -> (Plugins, Folder) {
    let data = Folder::new();
    (Plugins::new(data.path().join("plugins")), data)
}

#[test]
fn installing_a_plugin_copies_it_into_the_folder_and_lists_it() {
    let (plugins, data) = plugins();

    let installed = plugins.install(&echo()).unwrap();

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
    plugins.install(plugin(&manifest, "<p>one</p>", "1").path()).unwrap();

    let installed = plugins.install(plugin(&manifest, "<p>two</p>", "2").path()).unwrap();

    assert!(installed.updated);
    assert!(plugins.load("echo").unwrap().page().contains("<p>two</p>"));
    assert_eq!(plugins.list().len(), 1);
}

#[test]
fn a_plugin_written_for_another_interface_is_refused_and_leaves_what_is_installed() {
    let (plugins, _data) = plugins();
    plugins.install(&echo()).unwrap();
    let newer = plugin(&format!("{{\"name\":\"echo\",\"interface\":{}}}", INTERFACE + 1), "<p>new</p>", "1");

    let result = plugins.install(newer.path());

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
        let result = plugins.install(folder.path());
        assert!(matches!(result, Err(PluginError::Read { .. } | PluginError::Manifest { .. })), "{result:?}");
    }
    assert!(plugins.list().is_empty());
}

#[test]
fn a_name_that_could_leave_the_folder_is_refused() {
    let (plugins, data) = plugins();
    data.write("secret/plugin.json", "{}");

    for name in ["../secret", "a/b", "", ".hidden", "Upper", "a b", &"x".repeat(65)] {
        let manifest = format!("{{\"name\":{},\"interface\":{INTERFACE}}}", serde_json::json!(name));
        let installing = plugins.install(plugin(&manifest, "<p></p>", "1").path());
        assert!(matches!(installing, Err(PluginError::BadName(_))), "{name:?}: {installing:?}");
        assert!(matches!(plugins.load(name), Err(PluginError::BadName(_))), "{name:?}");
        assert!(matches!(plugins.uninstall(name), Err(PluginError::BadName(_))), "{name:?}");
    }
}

#[test]
fn uninstalling_removes_the_plugin_and_an_unknown_one_is_an_error() {
    let (plugins, _data) = plugins();
    plugins.install(&echo()).unwrap();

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
    plugins.install(&echo()).unwrap();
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
    plugins.install(plugin(&manifest, "<p>bare</p>", "1").path()).unwrap();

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
        plugins.install(plugin(&manifest, index, "1").path()).unwrap();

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
    plugins.install(plugin(&manifest, "<p></p>", "const s = '</script><img src=x>';").path()).unwrap();

    let page = plugins.load("p").unwrap().page();

    assert!(!page.contains("</script><img"), "{page}");
}

#[test]
fn a_card_knows_its_window_until_it_ends() {
    let (plugins, _data) = plugins();
    let (id, _events) = plugins.open_card(WindowId(3), true);

    assert_eq!(plugins.window_of(id), Some(WindowId(3)));
    plugins.respond(id, serde_json::json!(1)).unwrap();
    assert_eq!(plugins.window_of(id), None);
}

#[test]
fn closing_a_window_tells_the_commands_waiting_in_it_that_the_cards_closed() {
    let (plugins, _data) = plugins();
    let (id, events) = plugins.open_card(WindowId(1), true);
    let (other, other_events) = plugins.open_card(WindowId(2), true);

    plugins.window_gone(WindowId(1), false);

    assert_eq!(events.unwrap().recv_timeout(Duration::from_secs(5)), Ok(PluginEvent::Closed));
    assert_eq!(plugins.window_of(id), None);
    assert_eq!(plugins.window_of(other), Some(WindowId(2)));
    assert_eq!(other_events.unwrap().recv_timeout(Duration::from_millis(50)), Err(RecvTimeoutError::Timeout));
}

#[test]
fn quitting_ends_the_commands_waiting_with_no_ending() {
    let (plugins, _data) = plugins();
    let (_id, events) = plugins.open_card(WindowId(1), true);

    plugins.window_gone(WindowId(1), true);

    assert_eq!(events.unwrap().recv_timeout(Duration::from_secs(5)), Err(RecvTimeoutError::Disconnected));
}
