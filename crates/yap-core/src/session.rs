//! A Session: one Program running in its own PTY. Output goes to a callback as raw bytes, input
//! and Size changes come back through the Session.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::{self, Sender};

use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};

/// How many bytes one read from the PTY takes at most: large enough that a burst of output (Claude
/// Code redrawing the screen) goes to the page in few chunks.
const READ_CHUNK: usize = 64 * 1024;

/// The `TERM` a Program sees. xterm.js emulates xterm, and every macOS install has its terminfo.
const TERM: &str = "xterm-256color";

/// The `LANG` a Program gets when yap has none, as when it's opened from Finder: without a UTF-8
/// locale, shells mangle anything outside ASCII.
const FALLBACK_LANG: &str = "en_US.UTF-8";

/// The shell a Session runs when `SHELL` isn't set: the macOS default.
const FALLBACK_SHELL: &str = "/bin/zsh";

/// A Session's grid, in rows and columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub rows: u16,
    pub cols: u16,
}

impl Size {
    fn to_pty(self) -> PtySize {
        PtySize { rows: self.rows, cols: self.cols, pixel_width: 0, pixel_height: 0 }
    }
}

/// What a Session runs.
#[derive(Debug, Clone)]
pub struct Program {
    program: String,
    args: Vec<String>,
    cwd: Option<PathBuf>,
}

impl Program {
    /// Runs `program`, looked up on `PATH` unless it's a path, with no arguments, in yap's own
    /// working directory.
    pub fn new(program: impl Into<String>) -> Self {
        Self { program: program.into(), args: Vec::new(), cwd: None }
    }

    /// The user's login shell (`SHELL`, else zsh) in their home directory. It runs as a login shell
    /// because yap opened from Finder inherits almost no `PATH`, and the login profile is where
    /// `claude` and the user's tools get onto it.
    pub fn login_shell() -> Self {
        let shell = std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| FALLBACK_SHELL.to_owned());
        let program = Self::new(shell).arg("-l");
        match std::env::var_os("HOME") {
            Some(home) => program.cwd(home),
            None => program,
        }
    }

    /// Adds `arg` after the ones before it.
    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into());
        self
    }

    /// Runs the Program in `dir`.
    pub fn cwd(mut self, dir: impl Into<PathBuf>) -> Self {
        self.cwd = Some(dir.into());
        self
    }

    fn to_command(&self) -> CommandBuilder {
        let mut command = CommandBuilder::new(&self.program);
        command.args(&self.args);
        if let Some(cwd) = &self.cwd {
            command.cwd(cwd);
        }
        command.env("TERM", TERM);
        command.env("COLORTERM", "truecolor");
        command.env("TERM_PROGRAM", "yap");
        command.env("TERM_PROGRAM_VERSION", crate::VERSION);
        if std::env::var_os("LANG").is_none() {
            command.env("LANG", FALLBACK_LANG);
        }
        command
    }
}

/// Why a Session couldn't start or take input.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    /// The system gave no PTY.
    #[error("can't open a PTY: {0}")]
    Open(String),
    /// The Program didn't start, usually because it doesn't exist.
    #[error("can't start {program}: {message}")]
    Start { program: String, message: String },
    /// The Program's input is gone, because it exited or stopped reading for good.
    #[error("can't send input to the Session: its Program has ended")]
    Ended,
    /// The PTY refused the new Size.
    #[error("can't resize the Session: {0}")]
    Resize(String),
}

/// One Program running in its own PTY. Dropping the Session kills the Program.
pub struct Session {
    master: Mutex<Box<dyn MasterPty + Send>>,
    input: Sender<Vec<u8>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
}

impl Session {
    /// Starts `program` in a new PTY of `size`. A thread of its own calls `on_output` with each
    /// chunk the Program writes, as raw bytes that may split a UTF-8 character, and then
    /// `on_exit` once with the Program's exit code (`None` when it can't be read).
    pub fn start(
        program: &Program,
        size: Size,
        mut on_output: impl FnMut(&[u8]) + Send + 'static,
        on_exit: impl FnOnce(Option<u32>) + Send + 'static,
    ) -> Result<Self, SessionError> {
        let pair = native_pty_system().openpty(size.to_pty()).map_err(|e| SessionError::Open(e.to_string()))?;
        let mut child = pair
            .slave
            .spawn_command(program.to_command())
            .map_err(|e| SessionError::Start { program: program.program.clone(), message: e.to_string() })?;
        // The Program holds the only other end now. Keeping ours would stop the reader from seeing
        // the end of output when the Program exits.
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().map_err(|e| SessionError::Open(e.to_string()))?;
        let writer = pair.master.take_writer().map_err(|e| SessionError::Open(e.to_string()))?;
        // The reader thread owns the child to wait on it; the Session keeps only a way to kill it,
        // so dropping the Session never waits behind that thread.
        let killer = child.clone_killer();

        std::thread::spawn(move || {
            let mut buffer = vec![0; READ_CHUNK];
            // macOS reports the Program's exit as an error (EIO) rather than a zero-length read:
            // both end the output.
            while let Ok(read @ 1..) = reader.read(&mut buffer) {
                on_output(&buffer[..read]);
            }
            let status = child.wait();
            on_exit(status.ok().map(|s| s.exit_code()));
        });

        // Writes block while the Program isn't reading, so a thread of their own does them, in the
        // order `write` queued them.
        let (input, queued) = mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || {
            let mut writer = writer;
            for bytes in queued {
                if writer.write_all(&bytes).and_then(|()| writer.flush()).is_err() {
                    break;
                }
            }
        });

        Ok(Self { master: Mutex::new(pair.master), input, killer: Mutex::new(killer) })
    }

    /// Sends `bytes` to the Program as if typed, after any input sent before. Never blocks: the
    /// bytes wait in a queue until the Program reads them.
    pub fn write(&self, bytes: &[u8]) -> Result<(), SessionError> {
        self.input.send(bytes.to_vec()).map_err(|_| SessionError::Ended)
    }

    /// Tells the PTY the grid is now `size`, which signals the Program to redraw (`SIGWINCH`).
    pub fn resize(&self, size: Size) -> Result<(), SessionError> {
        let master = self.master.lock().unwrap_or_else(|e| e.into_inner());
        master.resize(size.to_pty()).map_err(|e| SessionError::Resize(e.to_string()))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Best effort: the Program may have exited already, which is what we want anyway.
        let _ = self.killer.lock().unwrap_or_else(|e| e.into_inner()).kill();
    }
}
