//! A Session: one Program running in its own PTY. Output goes to a callback as raw bytes, input
//! and Size changes come back through the Session. As the output streams, the Session reads the
//! marks in it (ADR 0003, ADR 0006), so it can say what it runs, take Prompts, report its
//! Agent's state, and reload the Workspace's environment (ADR 0019).

mod environment;
mod marks;
mod prompt;
mod restore;
mod watched;

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Instant;

use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::agent::{self, AgentReport, AgentState};
use crate::saved::RestorePoint;
use crate::shell::{Shell, ShellIntegration};
use environment::Loads;
pub use environment::Reloaded;
use marks::{Mark, Scanner};
use prompt::{Queued, ShellAnswer};
pub use prompt::{Running, Sent};
pub(crate) use watched::CommandEnd;
use watched::Watched;

/// Held while a Session opens its PTY. macOS's `openpty` isn't thread-safe (it finds the terminal's
/// name through `ptsname`, which shares one buffer between threads), so two Sessions opening at
/// once, such as two Terminals starting together, can fail or get each other's terminal.
static OPENING: Mutex<()> = Mutex::new(());

/// How many bytes one read from the PTY takes at most: large enough that a burst of output (Claude
/// Code redrawing the screen) goes to the page in few chunks.
const READ_CHUNK: usize = 64 * 1024;

/// The `TERM` a Program sees. xterm.js emulates xterm, and every macOS install has its terminfo.
const TERM: &str = "xterm-256color";

/// The `LANG` a Program gets when yap has none, as when it's opened from Finder: without a UTF-8
/// locale, shells mangle anything outside ASCII.
const FALLBACK_LANG: &str = "en_US.UTF-8";

/// The variable Claude Code reads extra plugin folders from, separated by `:` (ADR 0006).
const PLUGIN_DIRS: &str = "CLAUDE_CODE_PLUGIN_DIRS";

/// The shell a Session runs when neither `SHELL` nor the user database names one: every system has it.
const FALLBACK_SHELL: &str = "/bin/sh";

/// The login shell the user database records for the user running yap: what `getpwuid` says on both
/// platforms. `None` when there's no entry, or it names no shell.
fn user_database_shell() -> Option<String> {
    let user = nix::unistd::User::from_uid(nix::unistd::Uid::current()).ok().flatten()?;
    user.shell.into_os_string().into_string().ok().filter(|shell| !shell.is_empty())
}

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
    env: Vec<(String, String)>,
    /// The names of the Workspace's variables in `env`, which reloading the environment replaces.
    workspace_names: BTreeSet<String>,
    /// The folder of yap's Claude Code plugin it was given.
    claude_plugin: Option<PathBuf>,
    /// The shell integration it reads, when it's a shell yap integrates with.
    integration: Option<(Shell, ShellIntegration)>,
}

impl Program {
    /// Runs `program`, looked up on `PATH` unless it's a path, with no arguments, in yap's own
    /// working directory.
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            cwd: None,
            env: Vec::new(),
            workspace_names: BTreeSet::new(),
            claude_plugin: None,
            integration: None,
        }
    }

    /// The user's login shell (see [`Program::login_shell_of`]), in the folder yap was started from, or in their
    /// home directory when yap was opened from Finder or the Dock (which start it in `/`). It runs
    /// as a login shell because yap opened from Finder inherits almost no `PATH`, and the login
    /// profile is where `claude` and the user's tools get onto it.
    pub fn login_shell() -> Self {
        let program = Self::login_shell_of(std::env::var("SHELL").ok(), user_database_shell());
        let started_in = std::env::current_dir().ok().filter(|dir| dir.parent().is_some());
        match started_in.or_else(|| std::env::var_os("HOME").map(PathBuf::from)) {
            Some(dir) => program.cwd(dir),
            None => program,
        }
    }

    /// A login shell, `-l`: the `shell` yap's environment names (`SHELL`), else the one the user
    /// database records for the user (`user_database`, from `getpwuid`: a desktop launcher
    /// starts yap without `SHELL`), else `/bin/sh`. Empty names count as none.
    pub fn login_shell_of(shell: Option<String>, user_database: Option<String>) -> Self {
        let named = |name: Option<String>| name.filter(|s| !s.is_empty());
        let shell = named(shell).or_else(|| named(user_database)).unwrap_or_else(|| FALLBACK_SHELL.to_owned());
        Self::new(shell).arg("-l")
    }

    /// What the Program runs: a program name, or a path.
    pub fn command(&self) -> &str {
        &self.program
    }

    /// The arguments the Program starts with.
    pub fn args(&self) -> &[String] {
        &self.args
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

    /// Sets `key` to `value` in the Program's environment, over yap's own.
    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }

    /// Sets the Workspace's `variables` in the Program's environment, over yap's own: those that
    /// reloading the environment later replaces, and unsets once they're gone (ADR 0019).
    pub fn environment(mut self, variables: impl IntoIterator<Item = (String, String)>) -> Self {
        for (key, value) in variables {
            self.workspace_names.insert(key.clone());
            self.env.push((key, value));
        }
        self
    }

    /// Gives the Claude Code the Program starts yap's Claude Code plugin in `dir`, after the plugin folders you set
    /// yourself (ADR 0006): a Claude started anywhere else never sees it.
    pub fn with_claude_plugin(mut self, dir: &Path) -> Self {
        let yours = self.env.iter().rev().find(|(k, _)| k == PLUGIN_DIRS).map(|(_, v)| v.clone());
        let dirs = plugin_dirs(yours.or_else(|| std::env::var(PLUGIN_DIRS).ok()), dir);
        self.claude_plugin = Some(dir.to_path_buf());
        self.env(PLUGIN_DIRS, dirs)
    }

    /// Makes the Program read yap's shell integration when it's zsh, bash or fish (ADR 0003), so
    /// its Session knows when it waits at its prompt and can start an Agent there. Any other
    /// Program is left as it is. Call it after `env`, which it reads.
    pub fn with_integration(mut self, integration: &ShellIntegration) -> Self {
        let Some(shell) = Shell::of(&self.program) else { return self };
        self.args = integration.apply(shell, &self.args, &mut self.env, |key| std::env::var(key).ok());
        self.integration = Some((shell, integration.clone()));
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
        for (key, value) in &self.env {
            command.env(key, value);
        }
        command
    }
}

/// The Claude Code plugin folders a Program gets: `yours`, the ones you set, then yap's plugin in
/// `plugin`.
fn plugin_dirs(yours: Option<String>, plugin: &Path) -> String {
    let plugin = plugin.to_string_lossy();
    match yours.filter(|dirs| !dirs.is_empty()) {
        Some(yours) => format!("{yours}:{plugin}"),
        None => plugin.into_owned(),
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
    /// The OS won't say what runs in the Session.
    #[error("can't tell what runs in the Session")]
    Unknown,
    /// The prompt file the shell reads couldn't be written.
    #[error("can't hand the Prompt to the shell: {0}")]
    PromptFile(String),
    /// The shell didn't answer the send key.
    #[error("{0} didn't take the Prompt: is its shell integration turned off?")]
    NoAnswer(String),
    /// The env file the shell loads the environment from couldn't be written.
    #[error("can't hand the environment to the shell: {0}")]
    EnvFile(String),
}

/// What a Session's Terminal shows besides its output: its Agent's state, and the Prompts waiting
/// in its queue.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Overview {
    /// The Agent's state, as it last reported it, or blocked while it waits for a Reply. `None`
    /// while no Agent reports one.
    pub agent: Option<AgentReport>,
    /// How many Prompts wait in the queue.
    pub queued: usize,
    /// Whether the shell has yet to load the environment yap reloaded, at its next prompt
    /// (ADR 0019).
    pub reload_waits: bool,
}

/// One Program running in its own PTY. Dropping the Session kills the Program.
pub struct Session {
    shared: Arc<Shared>,
}

/// Hears each new overview of a Session.
type OnOverview = Box<dyn Fn(&Overview) + Send>;

/// What the Session shares with the threads that read its output and work through its queue.
struct Shared {
    master: Mutex<Box<dyn MasterPty + Send>>,
    input: Sender<Vec<u8>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    /// The Program's process id, to ask the OS for its Working directory. `None` when the PTY
    /// library couldn't say.
    pid: Option<u32>,
    /// The name of the Program, as it was started.
    name: String,
    /// The shell whose integration the Program reads, and its files.
    integrated: Option<Integrated>,
    /// The folder of yap's Claude Code plugin the Program was given.
    claude_plugin: Option<PathBuf>,
    /// The environment the Program was given over yap's own.
    env: Vec<(String, String)>,
    state: Mutex<State>,
    /// Signalled whenever `state` changes.
    changed: Condvar,
    on_overview: Mutex<Option<OnOverview>>,
}

/// The shell whose integration a Session's Program reads, and the files yap hands it things in.
struct Integrated {
    shell: Shell,
    /// The command line the send key runs (ADR 0003).
    prompt_file: PathBuf,
    /// The environment the reload key, or the next prompt, loads (ADR 0019).
    env_file: PathBuf,
}

/// What the Session learnt from the marks in its output, and what waits to go to it.
#[derive(Default)]
struct State {
    /// Whether the shell integration has spoken.
    marks: bool,
    /// Whether the shell waits at its prompt, as its last mark says.
    at_prompt: bool,
    /// How many prompts and commands the shell's marks told of.
    commands: u64,
    /// The command line the shell runs, as its last mark gave it.
    command: Option<String>,
    /// How the shell answered the send key, while yap waits for it.
    answer: Option<ShellAnswer>,
    asking: bool,
    /// You were typing when the queue pressed the send key: it waits for the next prompt.
    typing_hold: bool,
    bracketed_paste: bool,
    agent: Option<AgentReport>,
    /// Since when an Agent runs, as the queue saw it.
    agent_since: Option<Instant>,
    /// The messages of the Replies the Agent waits for, by their guard's id.
    replies: Vec<(u64, String)>,
    queue: std::collections::VecDeque<Queued>,
    /// The last overview reported, so only changes are.
    reported: Overview,
    /// The command line whose end is told, until it is.
    watched: Option<Watched>,
    /// Where the Terminal would pick up again.
    restore: RestorePoint,
    /// The environments written for the shell, and which it loaded.
    environment: Loads,
    ended: bool,
}

impl State {
    fn overview(&self) -> Overview {
        let agent = match self.replies.last() {
            Some((_, message)) => Some(AgentReport {
                state: AgentState::Blocked,
                kind: Some("reply".to_owned()),
                app: self.agent.as_ref().and_then(|a| a.app.clone()),
                message: Some(message.clone()).filter(|m| !m.is_empty()),
            }),
            None => self.agent.clone(),
        };
        Overview { agent, queued: self.queue.len(), reload_waits: self.environment.waits() }
    }

    fn blocked(&self) -> bool {
        self.overview().agent.is_some_and(|a| a.state == AgentState::Blocked)
    }

    fn apply(&mut self, mark: Mark) {
        match mark {
            Mark::Prompt => {
                // A command ended: if it was an Agent, its Conversation isn't running any more.
                if self.marks && !self.at_prompt {
                    self.restore.conversation = None;
                }
                self.watched_prompt();
                self.commands += 1;
                self.marks = true;
                self.at_prompt = true;
                self.command = None;
                self.typing_hold = false;
                // The Agent left: what it was doing is over, but a result you haven't seen stays.
                self.agent.take_if(|a| !matches!(a.state, AgentState::Done | AgentState::Error));
            }
            Mark::Command(line) => {
                self.commands += 1;
                self.marks = true;
                self.at_prompt = false;
                self.command = line;
                self.watched_command();
                if self.asking {
                    self.answer = Some(ShellAnswer::Started);
                }
            }
            Mark::Typing if self.asking => self.answer = Some(ShellAnswer::Typing),
            Mark::Ready if self.asking => self.answer = Some(ShellAnswer::Ready),
            Mark::Typing | Mark::Ready | Mark::AgentStateQuery => {}
            Mark::Environment(count) => self.environment.loaded(count),
            Mark::AgentState(report) => self.agent = report,
            Mark::BracketedPaste(on) => self.bracketed_paste = on,
        }
    }
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Wakes whoever waits on the state, and reports the overview if it changed. Call it without
    /// holding the state.
    fn changed(&self) {
        self.changed.notify_all();
        let overview = {
            let mut state = self.state();
            let overview = state.overview();
            if overview == state.reported {
                return;
            }
            state.reported = overview.clone();
            overview
        };
        if let Some(on_overview) = self.on_overview.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            on_overview(&overview);
        }
    }

    fn write(&self, bytes: &[u8]) -> Result<(), SessionError> {
        self.input.send(bytes.to_vec()).map_err(|_| SessionError::Ended)
    }

    /// The process leading the Session's foreground.
    fn foreground_leader(&self) -> Option<u32> {
        let leader = self.master.lock().unwrap_or_else(|e| e.into_inner()).process_group_leader()?;
        u32::try_from(leader).ok()
    }

    fn foreground_name(&self) -> Option<String> {
        let command = command_of(self.foreground_leader()?)?;
        let first = command.split_whitespace().next()?;
        // A login shell is started as `-zsh`; a path names the program by its last part.
        let name = first.rsplit('/').next().unwrap_or(first).trim_start_matches('-');
        (!name.is_empty()).then(|| name.to_owned())
    }
}

/// Tells apart the prompt and env files of the Sessions one yap starts.
static NEXT_PROMPT_FILE: AtomicU64 = AtomicU64::new(0);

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
        let mut command = program.to_command();
        let integrated = program.integration.as_ref().map(|(shell, integration)| {
            let n = NEXT_PROMPT_FILE.fetch_add(1, Ordering::Relaxed);
            let prompt_file = integration.prompts().join(format!("prompt-{}-{n}", std::process::id()));
            let env_file = integration.prompts().join(format!("env-{}-{n}", std::process::id()));
            command.env("YAP_PROMPT_FILE", &prompt_file);
            command.env("YAP_ENV_FILE", &env_file);
            Integrated { shell: *shell, prompt_file, env_file }
        });
        let pair = {
            // One at a time: see `OPENING`.
            let _opening = OPENING.lock().unwrap_or_else(|e| e.into_inner());
            native_pty_system().openpty(size.to_pty()).map_err(|e| SessionError::Open(e.to_string()))?
        };
        let mut child = pair
            .slave
            .spawn_command(command)
            .map_err(|e| SessionError::Start { program: program.program.clone(), message: e.to_string() })?;
        // The Program holds the only other end now. Keeping ours would stop the reader from seeing
        // the end of output when the Program exits.
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().map_err(|e| SessionError::Open(e.to_string()))?;
        let writer = pair.master.take_writer().map_err(|e| SessionError::Open(e.to_string()))?;
        // The reader thread owns the child to wait on it; the Session keeps only a way to kill it,
        // so dropping the Session never waits behind that thread.
        let killer = child.clone_killer();
        let pid = child.process_id();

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

        let shared = Arc::new(Shared {
            master: Mutex::new(pair.master),
            input,
            killer: Mutex::new(killer),
            pid,
            name: program.program.rsplit('/').next().unwrap_or(&program.program).to_owned(),
            integrated,
            claude_plugin: program.claude_plugin.clone(),
            env: program.env.clone(),
            state: Mutex::new(State {
                environment: Loads::started_with(program.workspace_names.clone()),
                ..State::default()
            }),
            changed: Condvar::new(),
            on_overview: Mutex::new(None),
        });

        let reading = Arc::clone(&shared);
        std::thread::spawn(move || {
            let mut buffer = vec![0; READ_CHUNK];
            let mut scanner = Scanner::default();
            // macOS reports the Program's exit as an error (EIO) rather than a zero-length read:
            // both end the output.
            while let Ok(read @ 1..) = reader.read(&mut buffer) {
                let marks = scanner.scan(&buffer[..read]);
                if !marks.is_empty() {
                    let mut state = reading.state();
                    for mark in marks {
                        // Answered before the page sees the chunk, so before xterm.js answers the
                        // device-attributes probe that follows the query (ADR 0006).
                        if mark == Mark::AgentStateQuery {
                            // Best effort: the Program has ended if its input is gone.
                            let _ = reading.write(agent::QUERY_ANSWER);
                        }
                        state.apply(mark);
                    }
                    drop(state);
                    reading.changed();
                    reading.tell_command_end(false);
                }
                on_output(&buffer[..read]);
            }
            let status = child.wait();
            reading.state().ended = true;
            reading.changed();
            reading.tell_command_end(true);
            on_exit(status.ok().map(|s| s.exit_code()));
        });

        let queue = Arc::clone(&shared);
        std::thread::spawn(move || prompt::work_through_queue(&queue));

        let kept = Arc::clone(&shared);
        std::thread::spawn(move || restore::keep_restore_point(&kept));

        Ok(Self { shared })
    }

    /// Sends `bytes` to the Program as if typed, after any input sent before. Never blocks: the
    /// bytes wait in a queue until the Program reads them.
    pub fn write(&self, bytes: &[u8]) -> Result<(), SessionError> {
        self.shared.write(bytes)
    }

    /// Tells the PTY the grid is now `size`, which signals the Program to redraw (`SIGWINCH`).
    pub fn resize(&self, size: Size) -> Result<(), SessionError> {
        let master = self.shared.master.lock().unwrap_or_else(|e| e.into_inner());
        master.resize(size.to_pty()).map_err(|e| SessionError::Resize(e.to_string()))
    }

    /// The Program's Working directory right now, as the OS reports it, so it follows `cd` in a
    /// shell. `None` once the Program has exited, or when the OS won't say.
    pub fn working_dir(&self) -> Option<PathBuf> {
        working_dir_of(self.shared.pid?)
    }

    /// The name of what runs in the Session's foreground right now: the command a shell started
    /// (`claude`, `vim`), or the shell itself while it waits at its prompt. It's the name the
    /// command was started as, so Claude Code is `claude` even though node runs it. `None` once the
    /// Program has exited, or when the OS won't say.
    pub fn foreground_name(&self) -> Option<String> {
        self.shared.foreground_name()
    }

    /// Calls `on_overview` with the Session's overview each time it changes, from whichever thread
    /// changed it. Replaces the one set before.
    pub fn on_overview(&self, on_overview: impl Fn(&Overview) + Send + 'static) {
        *self.shared.on_overview.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(on_overview));
    }

    /// The Session's overview right now.
    pub fn overview(&self) -> Overview {
        self.shared.state().overview()
    }

    /// Tells the Session you've seen its Terminal: a done Agent turns idle, or, back at the shell's
    /// prompt, shows no state any more.
    pub fn seen(&self) {
        {
            let mut state = self.shared.state();
            let at_prompt = state.at_prompt;
            if let Some(agent) =
                state.agent.as_mut().filter(|a| matches!(a.state, AgentState::Done | AgentState::Error))
            {
                if at_prompt {
                    state.agent = None;
                } else if agent.state == AgentState::Done {
                    agent.state = AgentState::Idle;
                }
            }
        }
        self.shared.changed();
    }

    /// Shows the Session's Agent as blocked, waiting for your Reply with `message`, until the
    /// guard is dropped: the Agent reports working while its `yap … --wait` runs (#6).
    pub fn wait_for_reply(&self, message: &str) -> ReplyWait {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        self.shared.state().replies.push((id, message.to_owned()));
        self.shared.changed();
        ReplyWait { shared: Arc::clone(&self.shared), id }
    }
}

/// While it lives, the Session's Agent shows as blocked on a Reply (see `Session::wait_for_reply`).
pub struct ReplyWait {
    shared: Arc<Shared>,
    id: u64,
}

impl Drop for ReplyWait {
    fn drop(&mut self) {
        self.shared.state().replies.retain(|(id, _)| *id != self.id);
        self.shared.changed();
    }
}

/// Where `ps` is on every macOS install. A full path, because yap opened from Finder has almost
/// no `PATH`.
#[cfg(target_os = "macos")]
const PS: &str = "/bin/ps";

/// The command line process `pid` runs, as `ps` shows it: the arguments as the process set them
/// (Claude Code renames itself `claude`). macOS has no `/proc`, and reading it directly needs
/// `unsafe` FFI (`sysctl`), so this asks `ps`.
#[cfg(target_os = "macos")]
fn command_of(pid: u32) -> Option<String> {
    let output = std::process::Command::new(PS).args(["-o", "args=", "-p", &pid.to_string()]).output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// The command line process `pid` runs, from `/proc`, its arguments joined by spaces.
#[cfg(not(target_os = "macos"))]
fn command_of(pid: u32) -> Option<String> {
    let bytes = std::fs::read(Path::new("/proc").join(pid.to_string()).join("cmdline")).ok()?;
    Some(String::from_utf8_lossy(&bytes).replace('\0', " ").trim().to_owned())
}

/// Where `lsof` is on every macOS install. A full path, because yap opened from Finder has almost
/// no `PATH`.
#[cfg(target_os = "macos")]
const LSOF: &str = "/usr/sbin/lsof";

/// The Working directory of process `pid`. macOS has no `/proc`, and reading it directly needs
/// `unsafe` FFI (`proc_pidinfo`), so this asks `lsof`. It takes a few milliseconds, which is fine
/// for something asked when the user opens a file.
#[cfg(target_os = "macos")]
fn working_dir_of(pid: u32) -> Option<PathBuf> {
    let output =
        std::process::Command::new(LSOF).args(["-a", "-p", &pid.to_string(), "-d", "cwd", "-Fn"]).output().ok()?;
    if !output.status.success() {
        return None;
    }
    // `-Fn` prints one field per line; the one starting with `n` is the name.
    let stdout = String::from_utf8(output.stdout).ok()?;
    stdout.lines().find_map(|line| line.strip_prefix('n')).map(|dir| Path::new(dir).to_path_buf())
}

/// The Working directory of process `pid`, from `/proc`.
#[cfg(not(target_os = "macos"))]
fn working_dir_of(pid: u32) -> Option<PathBuf> {
    std::fs::read_link(Path::new("/proc").join(pid.to_string()).join("cwd")).ok()
}

impl Drop for Session {
    fn drop(&mut self) {
        // Ends the thread that works through the queue.
        self.shared.state().ended = true;
        self.shared.changed.notify_all();
        // Before the Program is killed, which closing the Terminal does.
        self.shared.tell_command_end(true);
        if let Some(integrated) = &self.shared.integrated {
            // Best effort: what's left of it in the integration's folder is only clutter.
            let _ = std::fs::remove_file(&integrated.env_file);
        }
        // Best effort: the Program may have exited already, which is what we want anyway.
        let _ = self.shared.killer.lock().unwrap_or_else(|e| e.into_inner()).kill();
    }
}
