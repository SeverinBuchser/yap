//! A Plugin's Backend at work (ADR 0013): the program yap runs beside one of its Cards, which it talks
//! to in JSON lines on its stdin and stdout. This starts it, writes it lines, reads what it writes,
//! keeps the end of its stderr, and stops it.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use nix::sys::signal::{Signal, kill};
use nix::unistd::Pid;
use serde::Deserialize;

/// How long a Backend has to exit by itself once it has read `closed` and its stdin ended, and then
/// again after SIGTERM, before it's killed.
const GRACE: Duration = Duration::from_secs(1);

/// How much of the end of a Backend's stderr is kept, to show in its Card when it fails.
const STDERR_TAIL: usize = 4000;

/// Folders where programs you install live, added to a Backend's `PATH` when it lacks them: an app
/// started from the Finder or the Dock gets a `PATH` without them, so a Backend running `docker`
/// wouldn't find it. Docker Desktop puts `docker` in `~/.docker/bin` unless it's allowed to link it
/// into `/usr/local/bin`, and keeps it in its app either way. A `~/` folder is in `HOME`.
const EXTRA_PATH: [&str; 4] =
    ["/opt/homebrew/bin", "/usr/local/bin", "~/.docker/bin", "/Applications/Docker.app/Contents/Resources/bin"];

/// A line a Backend wrote, by where it goes.
#[derive(Debug, Deserialize)]
#[serde(tag = "to", content = "message", rename_all = "snake_case")]
pub(super) enum Line {
    /// To its Card's Frontend, as `receive` gets it.
    Card(serde_json::Value),
    /// To the command that opened its Card, if one waits on it.
    Command(serde_json::Value),
    /// The final response: the waiting command prints it, and the Card closes.
    Respond(serde_json::Value),
    /// A command line to run in a new Terminal in its Card's window (ADR 0015).
    Terminal(TerminalLine),
}

/// What a `terminal` line asks for.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(super) enum TerminalLine {
    /// Only the command line: the Backend hears nothing of the Terminal.
    Run(String),
    /// The command line, with the `id` the Backend hears of the Terminal by once the command ends
    /// (ADR 0021).
    Heard { run: String, id: String },
}

/// Why a Backend couldn't be started: the Card says it, in place of its page.
#[derive(Debug, thiserror::Error)]
pub(super) enum StartError {
    /// `plugin.json`'s `backend` is empty.
    #[error("its Backend names no program")]
    NoProgram,
    /// The program can't be run.
    #[error("can't start its Backend {}: {source}", path.display())]
    Spawn { path: PathBuf, source: std::io::Error },
    /// Its pipes or process id can't be had.
    #[error("its Backend's {0} can't be had")]
    Unreachable(&'static str),
}

/// How a Backend ended by itself.
#[derive(Debug)]
pub(super) enum Exit {
    /// It exited with 0.
    Done,
    /// It failed: what to show, the end of its stderr.
    Failed(String),
}

/// A Backend that runs.
pub(super) struct Backend {
    pid: Pid,
    stdin: Mutex<Option<ChildStdin>>,
    /// Hears once when it has exited, for `stop`.
    exited: Mutex<Option<Receiver<()>>>,
}

/// What a Backend's program is, and how it's started.
pub(super) struct Program<'a> {
    /// The program and its arguments, as `plugin.json` names them.
    pub(super) words: &'a [String],
    /// The Plugin's folder, which it runs in and which a program given as a path is in.
    pub(super) folder: Option<&'a Path>,
    /// yap's own binary, which the program `yap` names (ADR 0014).
    pub(super) yap: &'a Path,
    /// The Plugin's name, for what yap logs about it.
    pub(super) plugin: &'a str,
}

impl Backend {
    /// Starts `program`. `on_line` gets each line it writes, and `on_exit` how it ended, after its
    /// last line, whether or not it was stopped. Fails when it can't be started.
    pub(super) fn start(
        program: &Program<'_>,
        mut on_line: impl FnMut(Line) + Send + 'static,
        on_exit: impl FnOnce(Exit) + Send + 'static,
    ) -> Result<Self, StartError> {
        let [name, args @ ..] = program.words else { return Err(StartError::NoProgram) };
        let path = match (name.as_str(), program.folder) {
            ("yap", _) => program.yap.to_path_buf(),
            (name, Some(folder)) if name.contains('/') => folder.join(name),
            (name, _) => PathBuf::from(name),
        };
        let mut command = Command::new(&path);
        command
            .args(args)
            .env("PATH", path_with_extras())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(folder) = program.folder {
            command.current_dir(folder);
        }
        let mut child = command.spawn().map_err(|source| StartError::Spawn { path: path.clone(), source })?;
        let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
            return Err(StartError::Unreachable("output"));
        };
        let pid = Pid::from_raw(i32::try_from(child.id()).map_err(|_| StartError::Unreachable("process id"))?);
        let stdin = child.stdin.take();
        let tail = std::thread::spawn(move || stderr_tail(stderr));
        let (exited_tx, exited) = mpsc::channel();
        let plugin = program.plugin.to_owned();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if line.trim().is_empty() {
                    continue;
                }
                match serde_json::from_str(&line) {
                    Ok(line) => on_line(line),
                    // Best effort: one line it got wrong doesn't end the Card.
                    Err(e) => {
                        eprintln!("yap: the Backend of the Plugin {plugin} wrote a line yap doesn't know ({e}): {line}")
                    }
                }
            }
            let status = child.wait();
            let tail = tail.join().unwrap_or_default();
            // Best effort: `stop` may not be listening, when it was never called.
            let _ = exited_tx.send(());
            on_exit(match status {
                Ok(status) if status.success() => Exit::Done,
                Ok(status) => Exit::Failed(failure(&status, &tail)),
                Err(e) => Exit::Failed(format!("can't tell how its Backend ended: {e}")),
            });
        });
        Ok(Self { pid, stdin: Mutex::new(stdin), exited: Mutex::new(Some(exited)) })
    }

    /// Writes it `{"from": from, "message": message}`, or without `message` when it's `None`. Best
    /// effort: a Backend that has exited reads nothing more.
    pub(super) fn write(&self, from: &str, message: Option<serde_json::Value>) {
        let line = match message {
            Some(message) => serde_json::json!({ "from": from, "message": message }),
            None => serde_json::json!({ "from": from }),
        };
        let mut stdin = self.stdin.lock().unwrap_or_else(|e| e.into_inner());
        let Some(pipe) = stdin.as_mut() else { return };
        if writeln!(pipe, "{line}").and_then(|()| pipe.flush()).is_err() {
            *stdin = None;
        }
    }

    /// Stops it: writes `closed` and ends its stdin, then, if it hasn't exited within `GRACE`, sends
    /// SIGTERM, and kills it after another `GRACE`. Returns at once; with `now`, as yap quits, it
    /// sends SIGTERM at once and doesn't wait.
    pub(super) fn stop(&self, now: bool) {
        self.write("closed", None);
        self.stdin.lock().unwrap_or_else(|e| e.into_inner()).take();
        let Some(exited) = self.exited.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
        let pid = self.pid;
        if now {
            if exited.try_recv().is_err() {
                // Best effort: it may have exited just now.
                let _ = kill(pid, Signal::SIGTERM);
            }
            return;
        }
        std::thread::spawn(move || {
            for signal in [Signal::SIGTERM, Signal::SIGKILL] {
                if exited.recv_timeout(GRACE) != Err(mpsc::RecvTimeoutError::Timeout) {
                    return;
                }
                // Best effort: it may have exited just now.
                let _ = kill(pid, signal);
            }
        });
    }
}

/// yap's `PATH`, with `EXTRA_PATH` after it where it lacks them.
fn path_with_extras() -> std::ffi::OsString {
    let mut paths: Vec<PathBuf> =
        std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    for extra in EXTRA_PATH {
        let extra = match (extra.strip_prefix("~/"), &home) {
            (Some(folder), Some(home)) => home.join(folder),
            // Without a home there's no `~/` folder to add.
            (Some(_), None) => continue,
            (None, _) => PathBuf::from(extra),
        };
        if !paths.contains(&extra) {
            paths.push(extra);
        }
    }
    std::env::join_paths(paths).unwrap_or_default()
}

/// The last `STDERR_TAIL` bytes of `stderr`, read to its end.
fn stderr_tail(stderr: impl Read) -> String {
    let mut tail = VecDeque::with_capacity(STDERR_TAIL);
    for byte in BufReader::new(stderr).bytes().map_while(Result::ok) {
        if tail.len() == STDERR_TAIL {
            tail.pop_front();
        }
        tail.push_back(byte);
    }
    String::from_utf8_lossy(&tail.into_iter().collect::<Vec<u8>>()).into_owned()
}

/// What a Card shows when its Backend failed: how it ended, and the end of its stderr.
fn failure(status: &std::process::ExitStatus, tail: &str) -> String {
    let how = match status.code() {
        Some(code) => format!("its Backend exited with {code}"),
        None => "its Backend was stopped by a signal".to_owned(),
    };
    match tail.trim() {
        "" => how,
        tail => format!("{how}:\n{tail}"),
    }
}
