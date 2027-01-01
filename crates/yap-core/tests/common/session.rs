//! A Session started for a test, with everything it reported so far, and a fake Agent.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use yap_core::{Overview, Program, Session, Size};

use super::Folder;

pub(crate) const SIZE: Size = Size { rows: 24, cols: 80 };

/// How long a test waits for a Program before it fails.
pub(crate) const TIMEOUT: Duration = Duration::from_secs(10);

/// A started Session with everything it reported so far.
pub(crate) struct Running {
    pub(crate) session: Session,
    output: Arc<Mutex<Vec<u8>>>,
    exit: Arc<Mutex<Option<Option<u32>>>>,
    overviews: Arc<Mutex<Vec<Overview>>>,
}

impl Running {
    pub(crate) fn start(program: &Program) -> Self {
        let output = Arc::new(Mutex::new(Vec::new()));
        let exit = Arc::new(Mutex::new(None));
        let overviews = Arc::new(Mutex::new(Vec::new()));
        let (out, ended, seen) = (Arc::clone(&output), Arc::clone(&exit), Arc::clone(&overviews));
        let session = Session::start(
            program,
            SIZE,
            move |bytes| out.lock().unwrap().extend_from_slice(bytes),
            move |code| *ended.lock().unwrap() = Some(code),
        )
        .unwrap();
        session.on_overview(move |overview| seen.lock().unwrap().push(overview.clone()));
        Self { session, output, exit, overviews }
    }

    pub(crate) fn output(&self) -> String {
        String::from_utf8_lossy(&self.output.lock().unwrap()).into_owned()
    }

    pub(crate) fn wait_for_output(&self, text: &str) {
        wait_for(|| self.output().contains(text), || format!("output never contained {text:?}: {:?}", self.output()));
    }

    /// Waits until `text` is in the output `times` times.
    pub(crate) fn wait_for_output_times(&self, text: &str, times: usize) {
        wait_for(
            || self.output().matches(text).count() >= times,
            || format!("output never contained {text:?} {times} times: {:?}", self.output()),
        );
    }

    pub(crate) fn wait_for_exit(&self) -> Option<u32> {
        wait_until(|| self.exit.lock().unwrap().is_some(), "the Program never reported its exit");
        self.exit.lock().unwrap().unwrap()
    }

    pub(crate) fn exited(&self) -> Arc<Mutex<Option<Option<u32>>>> {
        Arc::clone(&self.exit)
    }

    /// Every overview the Session reported so far, oldest first.
    pub(crate) fn overviews(&self) -> Vec<Overview> {
        self.overviews.lock().unwrap().clone()
    }
}

pub(crate) fn wait_until(condition: impl FnMut() -> bool, failure: &str) {
    wait_for(condition, || failure.to_owned());
}

/// Waits until `condition` holds, failing with `failure()` once it's waited `TIMEOUT`.
pub(crate) fn wait_for(mut condition: impl FnMut() -> bool, failure: impl Fn() -> String) {
    let start = Instant::now();
    while !condition() {
        assert!(start.elapsed() < TIMEOUT, "{}", failure());
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Where `name` is on the tests' own `PATH`, if it's installed.
pub(crate) fn installed(name: &str) -> Option<String> {
    let path = std::env::var_os("PATH")?;
    let found = std::env::split_paths(&path).map(|dir| dir.join(name)).find(|file| file.is_file())?;
    Some(found.to_string_lossy().into_owned())
}

/// Whether the shell at `path` can bind yap's keys: bash 3 (macOS's `/bin/bash`) can't.
pub(crate) fn binds_keys(path: &str) -> bool {
    let version = std::process::Command::new(path).args(["-c", "echo ${BASH_VERSINFO[0]}"]).output().unwrap();
    String::from_utf8_lossy(&version.stdout).trim().parse::<u32>().map_or(true, |major| major >= 4)
}

/// Runs `script` with `/bin/sh`.
pub(crate) fn sh(script: &str) -> Program {
    Program::new("/bin/sh").arg("-c").arg(script)
}

/// A fake `claude`: it says what it was started with, reports each line it reads, and on the line
/// `report <pairs>` prints an OSC 7501 report with those pairs. It lists itself in `claude agents
/// --json` with the Conversation `first`, or the one the line `conversation <id>` gave it.
const FAKE_AGENT: &str = r#"#!/bin/sh
if [ "$1" = agents ]; then cat "$HOME/agents.json"; exit; fi
case "$*" in *no-such-conversation*) echo "no conversation found"; exit 1 ;; esac
list() { printf '[{"id": "x"}, {"pid": %s, "sessionId": "%s"}]' $$ "$1" > "$HOME/agents.json"; }
list first
printf 'claude started with: %s\n' "$*"
while IFS= read -r line; do
  case "$line" in
    "conversation "*) list "${line#conversation }" ;;
    "report "*) printf '\033]7501;%s\007' "${line#report }" ;;
    *) printf 'claude got: %s\n' "$line" ;;
  esac
done
"#;

/// A home folder of its own, with an empty `.zshrc` (so zsh asks nothing) and a fake `claude` on
/// the `PATH` the Programs started from it get.
pub(crate) struct Home {
    pub(crate) folder: Folder,
}

impl Home {
    pub(crate) fn new() -> Self {
        let folder = Folder::new();
        folder.write(".zshrc", "PS1='$ '\n");
        folder.write("bin/claude", FAKE_AGENT);
        make_executable(&folder.path().join("bin/claude"));
        Self { folder }
    }

    pub(crate) fn path(&self) -> &Path {
        self.folder.path()
    }

    /// `program` with this home and its `bin` first on `PATH`.
    pub(crate) fn program(&self, program: Program) -> Program {
        let path = format!("{}:/usr/bin:/bin:/usr/sbin:/sbin", self.path().join("bin").display());
        program
            .env("HOME", self.path().to_string_lossy())
            .env("PATH", path)
            .env("ZDOTDIR", self.path().to_string_lossy())
            // Ubuntu's /etc/zsh/zshrc runs compinit, which stops to ask about insecure folders when
            // the completions folder is writable by others, as /usr/local is on GitHub's runners.
            .env("skip_global_compinit", "1")
    }
}

fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}
