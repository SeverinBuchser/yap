//! What surrounds an update's restart: asking before it stops a Terminal's work, and telling you
//! once about each version.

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
/// daily check finds it.
#[derive(Debug, Default)]
pub struct Announced(Option<Version>);

impl Announced {
    /// Whether `version` is news: true the first time it's asked about, false after.
    pub fn first_time(&mut self, version: &Version) -> bool {
        if self.0.as_ref() == Some(version) {
            return false;
        }
        self.0 = Some(version.clone());
        true
    }
}
