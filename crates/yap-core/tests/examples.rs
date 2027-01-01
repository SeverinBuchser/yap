//! Seam A: the example Plugins of the guide to writing Plugins (`docs/plugins/examples`), in-process,
//! so the examples a Plugin's author copies keep working: each installs, and the `scripts` Backend
//! lists the Workspace's npm scripts and runs one in a new Terminal. That Backend runs with `node`,
//! which CI sets up from `.nvmrc`.

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use common::Folder;
use common::session::wait_for;
use serde_json::{Value, json};
use yap_core::{OpenWorkspace, PluginHost, Plugins, SettingsScope, WindowId, Workspace};

const WINDOW: WindowId = WindowId(1);

fn examples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/plugins/examples")
}

/// What the window heard from a Card's Backend: what reached its Frontend, Terminals it asked for,
/// and why it failed, if it did.
#[derive(Default)]
struct Host {
    frontend: Mutex<Vec<Value>>,
    terminals: Mutex<Vec<String>>,
    failed: Mutex<Option<String>>,
}

impl PluginHost for Host {
    fn to_frontend(&self, _window: WindowId, _id: u64, message: Value) {
        self.frontend.lock().unwrap().push(message);
    }
    fn end_card(&self, _window: WindowId, _id: u64) {}
    fn backend_failed(&self, _window: WindowId, _id: u64, why: String) {
        *self.failed.lock().unwrap() = Some(why);
    }
    fn open_terminal(&self, _window: WindowId, _id: u64, run: String, _hears: Option<u64>) {
        self.terminals.lock().unwrap().push(run);
    }
}

/// A Card of the installed `scripts` example, its Backend started, in the Workspace of a folder whose
/// package.json has two scripts.
struct Scripts {
    plugins: Plugins,
    host: Arc<Host>,
    id: u64,
    /// The folder's root, as the Backend hears it.
    root: String,
    data: Folder,
    folder: Folder,
}

impl Scripts {
    fn open() -> Self {
        let data = Folder::new();
        let plugins = Plugins::new(data.path().join("plugins"));
        plugins.install(&examples().join("scripts"), |_| true).unwrap();
        let host = Arc::new(Host::default());
        plugins.set_host(Arc::clone(&host) as Arc<dyn PluginHost>);
        let folder = Folder::repo(&[("package.json", r#"{ "scripts": { "dev": "vite", "test": "vitest run" } }"#)]);
        let workspace = Workspace::of_folder(folder.path()).unwrap();
        let root = folder.path().canonicalize().unwrap().to_str().unwrap().to_owned();
        let plugin = plugins.load("scripts").unwrap();
        let (id, _) = plugins.open_card(WINDOW, false, &plugin, json!(null));
        plugins.tell_workspace(WINDOW, id, &workspace);
        plugins.card_ready(id);
        Self { plugins, host, id, root, data, folder }
    }

    /// What the Backend sent the Frontend first, once it has.
    fn first_to_frontend(&self) -> Value {
        wait_for(
            || !self.host.frontend.lock().unwrap().is_empty(),
            || format!("the Backend sent its Card nothing; it failed: {:?}", self.host.failed.lock().unwrap()),
        );
        self.host.frontend.lock().unwrap()[0].clone()
    }

    /// The first Terminal the Backend asked for, once it has.
    fn first_terminal(&self) -> String {
        wait_for(
            || !self.host.terminals.lock().unwrap().is_empty(),
            || format!("the Backend asked for no Terminal; it failed: {:?}", self.host.failed.lock().unwrap()),
        );
        self.host.terminals.lock().unwrap()[0].clone()
    }
}

#[test]
fn every_example_plugin_installs_and_loads() {
    let data = Folder::new();
    let plugins = Plugins::new(data.path().join("plugins"));
    let folders: Vec<PathBuf> =
        std::fs::read_dir(examples()).unwrap().map(|entry| entry.unwrap().path()).filter(|p| p.is_dir()).collect();

    for folder in &folders {
        plugins.install(folder, |_| true).unwrap();
    }

    let names: Vec<String> = plugins.list().into_iter().filter(|p| !p.builtin).map(|p| p.name).collect();
    assert_eq!(names.len(), folders.len(), "{names:?}");
    for name in names {
        plugins.load(&name).unwrap();
    }
}

#[test]
fn the_scripts_example_sends_its_card_the_npm_scripts_of_each_place() {
    let scripts = Scripts::open();

    let sent = scripts.first_to_frontend();

    let place = &sent["places"][0];
    assert_eq!(place["root"], json!(scripts.root));
    assert_eq!(
        place["scripts"],
        json!([{ "name": "dev", "command": "vite" }, { "name": "test", "command": "vitest run" }])
    );
}

#[test]
fn the_scripts_example_runs_the_script_its_card_asks_for_in_a_new_terminal() {
    let scripts = Scripts::open();
    scripts.first_to_frontend();

    scripts.plugins.send(scripts.id, json!({ "run": { "root": scripts.root, "script": "dev" } })).unwrap();

    assert_eq!(scripts.first_terminal(), format!("cd '{}' && npm run 'dev'", scripts.root));
}

#[test]
fn the_scripts_example_runs_scripts_with_the_runner_you_set() {
    let scripts = Scripts::open();
    scripts.first_to_frontend();
    let settings = scripts.data.path().join("settings.json");
    let open = OpenWorkspace::open(scripts.folder.path(), Some(settings)).unwrap();
    let plugins = Arc::new(Plugins::new(scripts.data.path().join("plugins")));
    open.use_plugins(plugins);

    open.change_setting(SettingsScope::You, "scripts.runner", Some(json!("pnpm"))).unwrap();
    scripts.plugins.tell_settings(WINDOW, scripts.id, &open);
    scripts.plugins.send(scripts.id, json!({ "run": { "root": scripts.root, "script": "dev" } })).unwrap();

    assert_eq!(scripts.first_terminal(), format!("cd '{}' && pnpm run 'dev'", scripts.root));
}
