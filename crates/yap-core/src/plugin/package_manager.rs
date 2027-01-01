//! The machine's package manager, which a Built-in Plugin's Backend installs a missing program
//! with, in a Terminal (ADR 0022).

use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt;

/// A package manager yap knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PackageManager {
    Brew,
    Apt,
    Dnf,
    Pacman,
}

impl PackageManager {
    /// The first found in `path`, or in `PATH` without one: Homebrew, else apt, dnf or pacman.
    pub(super) fn find(path: Option<&OsStr>) -> Option<Self> {
        let path = path.map(OsStr::to_owned).or_else(|| std::env::var_os("PATH"))?;
        let found = |program: &str| {
            std::env::split_paths(&path).any(|folder| {
                let file = folder.join(program).metadata();
                file.is_ok_and(|file| file.is_file() && file.permissions().mode() & 0o111 != 0)
            })
        };
        [("brew", Self::Brew), ("apt", Self::Apt), ("dnf", Self::Dnf), ("pacman", Self::Pacman)]
            .into_iter()
            .find_map(|(program, manager)| found(program).then_some(manager))
    }

    /// The command line that installs `package`, its name as this manager packages it.
    pub(super) fn install(self, package: &str) -> String {
        match self {
            Self::Brew => format!("brew install {package}"),
            Self::Apt => format!("sudo apt install {package}"),
            Self::Dnf => format!("sudo dnf install {package}"),
            Self::Pacman => format!("sudo pacman -S {package}"),
        }
    }
}
