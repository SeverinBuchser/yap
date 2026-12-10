//! What surrounds an update's restart: asking before it stops a Terminal's work, and telling you
//! once about each version.

use std::path::{Path, PathBuf};

use super::Version;

/// What a restart asks first, given what each Terminal would lose (`Session::stops_on_restart`),
/// as `(Terminal number, what runs)` pairs: "Terminal 2 (claude, working) and Terminal 3
/// (npm run dev) will stop." `None` when no Terminal has anything worth asking about, so yap
/// restarts at once.
pub fn restart_warning(stopping: &[(u32, String)]) -> Option<String> {
    let named: Vec<String> = stopping.iter().map(|(terminal, what)| format!("Terminal {terminal} ({what})")).collect();
    let (last, rest) = named.split_last()?;
    let list = if rest.is_empty() { last.clone() } else { format!("{} and {last}", rest.join(", ")) };
    Some(format!("{list} will stop."))
}

/// The version you were last told about, so each release is announced once however often the
/// daily check finds it, and however often yap is relaunched.
#[derive(Debug, Default)]
pub struct Announced {
    version: Option<Version>,
    /// Where it's remembered between launches; `None` to remember it only while yap runs.
    file: Option<PathBuf>,
}

/// The file in yap's data folder that holds the version announced last.
const ANNOUNCED_FILE: &str = "announced-version";

impl Announced {
    /// What was announced before, as kept in `folder` (yap's data folder), which needn't exist yet.
    pub fn stored_in(folder: &Path) -> Self {
        let file = folder.join(ANNOUNCED_FILE);
        let version = std::fs::read_to_string(&file).ok().and_then(|text| text.trim().parse().ok());
        Self { version, file: Some(file) }
    }

    /// Whether `version` is news: true the first time it's asked about, false after.
    pub fn first_time(&mut self, version: &Version) -> bool {
        if self.version.as_ref() == Some(version) {
            return false;
        }
        self.version = Some(version.clone());
        if let Some(file) = &self.file {
            let written = file
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(file, version.to_string()));
            // Best effort: without it, the next launch announces this version again.
            if let Err(e) = written {
                eprintln!("yap: can't remember that {version} was announced, in {}: {e}", file.display());
            }
        }
        true
    }
}
