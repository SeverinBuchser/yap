//! A fake GitHub for self-update's tests: a repository's releases list and their assets, served by
//! `mockito`, and the zips a release holds.

use std::path::Path;
use std::process::Command;

use sha2::{Digest, Sha256};

use super::Folder;

/// A release a [`FakeReleases`] serves: its tag and its assets, with a `SHA256SUMS` listing them.
pub(crate) struct FakeRelease {
    tag: String,
    assets: Vec<(String, Vec<u8>)>,
    /// The assets `SHA256SUMS` lists with a hash that isn't their own, by name.
    wrong_hashes: Vec<String>,
}

impl FakeRelease {
    pub(crate) fn new(tag: &str) -> Self {
        Self { tag: tag.to_owned(), assets: Vec::new(), wrong_hashes: Vec::new() }
    }

    /// Attaches the asset `name` holding `contents`.
    pub(crate) fn asset(mut self, name: &str, contents: Vec<u8>) -> Self {
        self.assets.push((name.to_owned(), contents));
        self
    }

    /// Lists a hash in `SHA256SUMS` for the asset `name` that isn't its own.
    pub(crate) fn wrong_hash_for(mut self, name: &str) -> Self {
        self.wrong_hashes.push(name.to_owned());
        self
    }
}

/// A fake GitHub REST API for one repository, with its releases and their assets.
pub(crate) struct FakeReleases {
    server: mockito::ServerGuard,
    /// The releases list's mock, which counts the lookups.
    list: mockito::Mock,
}

impl FakeReleases {
    /// Serves `releases`, listed in the order given (GitHub lists the newest first).
    pub(crate) fn new(releases: Vec<FakeRelease>) -> Self {
        let mut server = mockito::Server::new();
        let url = server.url();
        let mut listed = Vec::new();
        for release in releases {
            let mut sums = String::new();
            let mut assets = Vec::new();
            for (name, contents) in &release.assets {
                let hash = if release.wrong_hashes.contains(name) { "f".repeat(64) } else { sha256_hex(contents) };
                sums.push_str(&format!("{hash}  {name}\n"));
                assets.push((name.clone(), contents.clone()));
            }
            assets.push(("SHA256SUMS".to_owned(), sums.into_bytes()));
            let mut listed_assets = Vec::new();
            for (name, contents) in assets {
                let path = format!("/download/{}/{name}", release.tag);
                server.mock("GET", path.as_str()).with_body(contents).create();
                listed_assets.push(serde_json::json!({ "name": name, "browser_download_url": format!("{url}{path}") }));
            }
            listed.push(serde_json::json!({ "tag_name": release.tag, "draft": false, "assets": listed_assets }));
        }
        let list = server
            .mock("GET", "/releases")
            .match_query(mockito::Matcher::Any)
            .with_body(serde_json::Value::Array(listed).to_string())
            // So `matched` says whether anything looked the releases up.
            .expect_at_least(1)
            .create();
        Self { server, list }
    }

    /// The fake repository's REST API base, as `YAP_RELEASES_API` would name it.
    pub(crate) fn api(&self) -> String {
        self.server.url()
    }

    /// Whether anything asked for the releases list.
    pub(crate) fn looked_up(&self) -> bool {
        self.list.matched()
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// A `.tar.gz` of the directory `root` holding `files` (paths relative to it, and contents), as `tar`
/// packs it.
pub(crate) fn tar_gz(root: &str, files: &[(&str, &str)]) -> Vec<u8> {
    let dir = Folder::new();
    for (path, contents) in files {
        dir.write(&format!("{root}/{path}"), contents);
    }
    let archive = dir.path().join("packed.archive");
    let out = Command::new("tar").arg("-C").arg(dir.path()).arg("-czf").arg(&archive).arg(root).output().unwrap();
    assert!(out.status.success(), "tar failed: {}", String::from_utf8_lossy(&out.stderr));
    std::fs::read(&archive).unwrap()
}

/// A `.zip` of the directory `root` holding `files` (paths relative to it, and contents), as `zip`
/// packs it.
pub(crate) fn zip(root: &str, files: &[(&str, &str)]) -> Vec<u8> {
    let dir = Folder::new();
    for (path, contents) in files {
        dir.write(&format!("{root}/{path}"), contents);
    }
    // With an extension, so `zip` doesn't add `.zip` to it.
    let archive = dir.path().join("packed.archive");
    let out = Command::new("zip").arg("-qry").arg(&archive).arg(root).current_dir(dir.path()).output().unwrap();
    assert!(out.status.success(), "zip failed: {}", String::from_utf8_lossy(&out.stderr));
    std::fs::read(&archive).unwrap()
}

/// Writes an executable file holding `contents` at `path`.
pub(crate) fn write_executable(path: &Path, contents: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}
