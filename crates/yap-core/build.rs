//! Embeds the Built-in Plugins (ADR 0014): every folder under `plugins/` at the repository's root,
//! so adding one is adding a folder, with no Rust to touch. Each becomes an entry of
//! `builtin_plugins.rs` in `OUT_DIR`, its three files included as text.

use std::fmt::Write as _;
use std::path::Path;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut out = String::from("&[\n");
    let mut folders: Vec<_> = std::fs::read_dir(&root)
        .map(|entries| {
            entries.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.join("plugin.json").is_file()).collect()
        })
        .unwrap_or_default();
    folders.sort();
    for folder in folders {
        let name = folder.file_name().and_then(|n| n.to_str()).expect("a Built-in Plugin's folder has a UTF-8 name");
        let file = |f: &str| {
            let path =
                folder.join(f).canonicalize().unwrap_or_else(|e| panic!("the Built-in Plugin {name} has no {f}: {e}"));
            println!("cargo:rerun-if-changed={}", path.display());
            format!("include_str!({:?})", path.display().to_string())
        };
        writeln!(
            out,
            "    Embedded {{ name: {name:?}, manifest: {}, index_html: {}, plugin_js: {} }},",
            file("plugin.json"),
            file("index.html"),
            file("plugin.js")
        )
        .expect("writing to a String can't fail");
    }
    out.push(']');
    let dest = Path::new(&std::env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("builtin_plugins.rs");
    std::fs::write(dest, out).expect("OUT_DIR can be written");
}
