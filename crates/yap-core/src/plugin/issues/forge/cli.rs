//! Running a Forge's CLI, and reading what it answers.

use std::ffi::{OsStr, OsString};
use std::process::{Command, Output, Stdio};

use serde::de::DeserializeOwned;

use super::{ForgeAccess, ForgeError, ForgeStatus, Install};
use crate::plugin::package_manager::PackageManager;
use crate::shell::Shell;

/// The option both CLIs narrow a list to `label` with: one argument, so a label starting with `-`
/// is never read as an option.
pub(super) fn label_option(label: &str) -> String {
    format!("--label={label}")
}

/// A Forge's CLI: its program, and where it's looked for.
pub(super) struct Cli {
    pub(super) program: &'static str,
    path: Option<OsString>,
}

impl Cli {
    /// `program`, looked for in `path` in place of `PATH` when given.
    pub(super) fn new(program: &'static str, path: Option<&OsStr>) -> Self {
        Self { program, path: path.map(OsStr::to_owned) }
    }

    /// A command line of it with `args`, which asks nothing on stdin.
    pub(super) fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(self.program);
        command.args(args).stdin(Stdio::null());
        if let Some(path) = &self.path {
            command.env("PATH", path);
        }
        command
    }

    fn output(&self, mut command: Command) -> Result<Output, ForgeError> {
        command.output().map_err(|source| match source.kind() {
            std::io::ErrorKind::NotFound => ForgeError::Missing(self.program.to_owned()),
            _ => ForgeError::Run { cli: self.program.to_owned(), source },
        })
    }

    /// The command line that signs it in to `host`. The host is quoted for the shell, which zsh,
    /// bash and fish read alike for what a host can hold.
    pub(super) fn sign_in(&self, host: &str) -> String {
        format!("{} auth login --hostname {}", self.program, Shell::Zsh.quote(host))
    }

    /// How to install it: with the package manager found, which has it as `package` names it, else
    /// from `page`.
    pub(super) fn install(&self, package: impl FnOnce(PackageManager) -> &'static str, page: &str) -> Install {
        match PackageManager::find(self.path.as_deref()) {
            Some(manager) => Install::Run(manager.install(package(manager))),
            None => Install::Page(page.to_owned()),
        }
    }

    /// The JSON it prints for `args`.
    pub(super) fn json<T: DeserializeOwned>(&self, args: &[&str]) -> Result<T, ForgeError> {
        let output = self.output(self.command(args))?;
        if !output.status.success() {
            let said = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(ForgeError::Failed { cli: self.program.to_owned(), said });
        }
        serde_json::from_slice(&output.stdout)
            .map_err(|source| ForgeError::Answer { cli: self.program.to_owned(), source })
    }

    /// What `auth status`, which both CLIs have, says of `host`. It's this CLI's when it's `home`,
    /// the Forge's own server, or the CLI has an account for it, usable or not: `listing`, an `auth
    /// status` of every host, has it then. `forge` is the Forge's name, for the messages.
    pub(super) fn status(
        &self,
        host: &str,
        home: &str,
        listing: &[&str],
        forge: &str,
    ) -> Result<ForgeStatus, ForgeError> {
        let program = self.program;
        let own = host.eq_ignore_ascii_case(home);
        let status = |claims, access| Ok(ForgeStatus { claims, access, cli: program.to_owned() });
        let output = match self.output(self.command(&["auth", "status", "--hostname", host])) {
            Ok(output) => output,
            Err(ForgeError::Missing(_)) => {
                let why = format!("yap reads {forge}'s Issues with {forge}'s CLI, {program}, which keeps your sign-in");
                return status(own, ForgeAccess::Missing(why));
            }
            Err(e) => return Err(e),
        };
        if output.status.success() {
            return status(true, ForgeAccess::SignedIn);
        }
        let said = [output.stdout, output.stderr].concat();
        let said = String::from_utf8_lossy(&said).trim().to_owned();
        status(own || self.lists(listing, host), ForgeAccess::SignedOut(said))
    }

    /// Whether the report of `args`, an `auth status` of every host, has `host` as a heading: a line
    /// of its own, which both CLIs give each host they have an account for. They exit with 1 when one
    /// of the accounts doesn't work, and may report on stderr, so both streams count.
    fn lists(&self, args: &[&str], host: &str) -> bool {
        let Ok(output) = self.output(self.command(args)) else { return false };
        [output.stdout, output.stderr]
            .iter()
            .any(|said| String::from_utf8_lossy(said).lines().any(|line| line.trim_end().eq_ignore_ascii_case(host)))
    }
}
