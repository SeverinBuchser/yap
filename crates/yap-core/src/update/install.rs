//! Replacing the install the running executable belongs to with a release's asset: the `yap.app`
//! bundle, as a whole.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

use super::{Release, Releases, UpdateError, Version, release_offered};

/// The platform a release asset is built for: its target triple.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    triple: String,
}

impl Target {
    /// The platform with target triple `triple`.
    pub fn new(triple: &str) -> Self {
        Target { triple: triple.to_owned() }
    }

    /// The platform this binary runs on, among those the release workflow builds; `None` on any
    /// other. Keep this table in step with `release_target` in `install.sh` and the matrix in
    /// `.github/workflows/release.yml`.
    pub fn current() -> Option<Target> {
        let triple = match (std::env::consts::OS, std::env::consts::ARCH) {
            ("macos", "aarch64") => "aarch64-apple-darwin",
            ("macos", "x86_64") => "x86_64-apple-darwin",
            _ => return None,
        };
        Some(Target::new(triple))
    }

    /// The name of `tag`'s asset for this platform, as `release.yml` names it.
    fn asset(&self, tag: &str) -> String {
        format!("yap-{tag}-{}.zip", self.triple)
    }
}

/// The bundle's name, which Tauri takes from `productName`.
const BUNDLE: &str = "yap.app";
/// The binary's path inside a bundle.
const BUNDLE_BINARY: &str = "Contents/MacOS/yap";

/// The bundle `exe` (a real path, symlinks resolved) is the binary of.
fn bundle_of(exe: &Path) -> Option<&Path> {
    exe.parent()
        .filter(|d| d.ends_with("Contents/MacOS"))
        .and_then(|d| d.parent()?.parent())
        .filter(|app| app.extension().is_some_and(|ext| ext == "app"))
}

/// Turns an error writing into the install at `path` into `NotWritable` when the user may not
/// write there, and into `Io` when something else went wrong (a full disk).
fn unwritable(path: &Path) -> impl Fn(io::Error) -> UpdateError + '_ {
    move |error| match error.kind() {
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
            UpdateError::NotWritable { path: path.to_owned() }
        }
        _ => UpdateError::Io { path: path.to_owned(), source: error },
    }
}

/// Looks for a release newer than the running one, and installs it in place of the running
/// executable's install. Blocks on the network.
pub struct Updater {
    releases: Releases,
    /// `None` on a platform the release workflow doesn't build for.
    target: Option<Target>,
    /// The running executable's real path, symlinks resolved.
    exe: PathBuf,
    running: Version,
}

impl Updater {
    /// Updates the install `exe` belongs to (a real path, symlinks resolved), from `releases`, for
    /// this platform, as the version this binary was built as.
    pub fn new(releases: Releases, exe: PathBuf) -> Self {
        Updater { releases, target: Target::current(), exe, running: Version::running() }
    }

    /// Installs `target`'s assets instead of this platform's.
    pub fn target(mut self, target: Target) -> Self {
        self.target = Some(target);
        self
    }

    /// Acts as if the install ran `running` rather than the version this binary was built as.
    pub fn running_as(mut self, running: Version) -> Self {
        self.running = running;
        self
    }

    /// The version the install runs now.
    pub fn running(&self) -> &Version {
        &self.running
    }

    /// The release this install is offered (see [`release_offered`]); `None` when it is current.
    pub fn newer(&self) -> Result<Option<Release>, UpdateError> {
        let releases = self.releases.list()?;
        Ok(release_offered(&self.running, &releases).cloned())
    }

    /// Replaces the install with `release`'s asset for this platform, once its hash matches
    /// `SHA256SUMS`. On any failure the install is left as it was. Refuses an install in a
    /// directory the user can't write to, pointing to the install script.
    pub fn install(&self, release: &Release) -> Result<(), UpdateError> {
        let app = bundle_of(&self.exe).ok_or_else(|| UpdateError::NotAnInstall { path: self.exe.clone() })?;
        let dir = app.parent().unwrap_or(Path::new("/"));
        // Unpacked beside the install, so it moves in by a rename on the same file system.
        let staging = tempfile::Builder::new().prefix(".yap-update").tempdir_in(dir).map_err(unwritable(dir))?;
        // The bundle moves out of `dir` as a whole, which needs write access to the bundle itself.
        tempfile::tempfile_in(app).map_err(unwritable(app))?;
        let target = self.target.as_ref().ok_or(UpdateError::NoPlatform)?;
        let name = target.asset(&release.tag);
        let url = |name: &str| release.assets.iter().find(|a| a.name == name).map(|a| a.url.clone());
        let asset_url =
            url(&name).ok_or_else(|| UpdateError::NoAsset { tag: release.tag.clone(), name: name.clone() })?;
        let sums_url = url("SHA256SUMS").ok_or_else(|| UpdateError::NoChecksums(release.tag.clone()))?;

        let sums = String::from_utf8_lossy(&self.releases.download(&sums_url)?).into_owned();
        let expected = listed_hash(&sums, &name).ok_or_else(|| UpdateError::NoChecksum(name.clone()))?;
        let archive = self.releases.download(&asset_url)?;
        if !hex(&Sha256::digest(&archive)).eq_ignore_ascii_case(expected) {
            return Err(UpdateError::HashMismatch(name));
        }

        let packed = staging.path().join(&name);
        fs::write(&packed, &archive).map_err(io_at(&packed))?;
        let unpacked = staging.path().join("unpacked");
        fs::create_dir(&unpacked).map_err(io_at(&unpacked))?;
        unpack(&packed, &unpacked).map_err(|message| UpdateError::Unpack { name: name.clone(), message })?;
        let new = unpacked.join(BUNDLE);
        if !new.join(BUNDLE_BINARY).is_file() {
            return Err(UpdateError::Unpack { name, message: format!("it holds no {BUNDLE}") });
        }
        swap_bundle(app, &new, &staging.path().join("old.app"))
    }
}

/// Puts the bundle `new` at `app`, moving the old one to `old` (inside the work dir, which goes
/// with it). Two renames: if the second fails, the old bundle goes back, so `app` is never
/// half-written.
fn swap_bundle(app: &Path, new: &Path, old: &Path) -> Result<(), UpdateError> {
    fs::rename(app, old).map_err(io_at(app))?;
    if let Err(error) = fs::rename(new, app) {
        // Best-effort: if even this fails, the error below is all there is to say.
        let _ = fs::rename(old, app);
        return Err(io_at(app)(error));
    }
    Ok(())
}

/// Unpacks `packed` into `into`, with the platform's own tools, as the install script does.
fn unpack(packed: &Path, into: &Path) -> Result<(), String> {
    let mut cmd = if cfg!(target_os = "macos") {
        // `ditto` keeps what a bundle needs (extended attributes, the signature's resources).
        let mut cmd = Command::new("ditto");
        cmd.arg("-x").arg("-k").arg(packed).arg(into);
        cmd
    } else {
        // Other systems only meet a bundle in tests.
        let mut cmd = Command::new("unzip");
        cmd.arg("-q").arg(packed).arg("-d").arg(into);
        cmd
    };
    let program = cmd.get_program().to_string_lossy().into_owned();
    let out = cmd.output().map_err(|e| format!("can't run {program}: {e}"))?;
    if !out.status.success() {
        return Err(format!("{program} failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(())
}

/// The hash `SHA256SUMS` lists for `name`: lines of `<hash>  <name>`, the name marked `*` in
/// binary mode.
fn listed_hash<'a>(sums: &'a str, name: &str) -> Option<&'a str> {
    sums.lines().find_map(|line| {
        let (hash, listed) = line.split_once(char::is_whitespace)?;
        (listed.trim_start().trim_start_matches('*') == name).then_some(hash)
    })
}

/// `bytes` in lower-case hex, as `SHA256SUMS` lists hashes.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Turns an error writing the update at `path` into an [`UpdateError`].
fn io_at(path: &Path) -> impl Fn(io::Error) -> UpdateError + '_ {
    move |source| UpdateError::Io { path: path.to_owned(), source }
}
