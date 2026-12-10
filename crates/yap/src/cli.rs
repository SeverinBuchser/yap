//! The CLI Agents (and you) drive the running app with (ADR 0005, issue #5): `yap <path>`,
//! `yap open`, `yap history` and `yap terminal` post to its endpoint, starting the app when it isn't
//! running (in a new window for `yap <path>` when another is open, #20), `yap update` installs the newest release (issue #17), and `yap save` saves the Workspace it has open (issue #10); with `--wait` they block until you reply and print the Reply (issue #6).

use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::Context;

use yap_core::client::{self, ClientError};
use yap_core::update::{Releases, Updater};
use yap_core::{OpenWorkspace, Workspace, is_workspace_file, server};

/// The skill `agent-help` prints: the one yap's Claude Code plugin gives Claude inside yap (ADR 0006).
const AGENT_HELP: &str = include_str!("../../../claude-plugin/skills/yap/SKILL.md");

/// How long the CLI waits for an app it started to listen.
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(15);

/// How often the CLI tries to reach an app it started.
const LAUNCH_POLL: Duration = Duration::from_millis(250);

const USAGE: &str = "usage: yap                      start yap in this folder
       yap <folder>             open that folder as the Workspace
       yap <file>.yap-workspace, yap <file>.code-workspace
                                open that Workspace file as the Workspace
       yap save <file> [--force]
                                save the Workspace as a Workspace file; --force overwrites one
       yap open <path> [--wait [--message <text>]]
                                show any file as a Viewer, in the Workspace or not
       yap history [<path>] [--commit <sha>] [--wait [--message <text>]]
                                show the History, narrowed to a file, with a commit selected
       yap terminal [--run <command>]
                                open a Terminal in the Workspace root, running the command
       yap update               install the newest release of yap in place of this one
       yap agent-help           print the guide for Agents (the yap skill)
       yap help                 print this
       yap --version            print the version

--wait blocks until you reply on the Card and prints the Reply as JSON:
{\"kind\":\"done\"}, {\"kind\":\"reply\",\"text\":…,\"references\":[…]}, or `Closed: …`.";

/// A command line the CLI understood.
#[derive(Debug, PartialEq)]
enum Request {
    Workspace { path: PathBuf },
    Save { path: PathBuf, force: bool },
    Open { path: PathBuf, wait: Option<String> },
    History { path: Option<PathBuf>, commit: Option<String>, wait: Option<String> },
    Terminal { run: Option<String> },
}

/// Runs the CLI with `args` (without the program name) and returns the exit code.
pub(crate) fn run(args: &[String]) -> i32 {
    match args {
        [flag] if matches!(flag.as_str(), "help" | "-h" | "--help") => {
            println!("{USAGE}");
            0
        }
        [flag] if flag == "-V" || flag == "--version" => {
            println!("yap {}", yap_core::VERSION);
            0
        }
        [command] if command == "agent-help" => {
            print!("{AGENT_HELP}");
            0
        }
        [command] if command == "update" => match update() {
            Ok(()) => 0,
            Err(e) => fail(&format!("{e:#}")),
        },
        [command, ..] if command == "update" => {
            eprintln!("yap: update takes no arguments\n{USAGE}");
            2
        }
        _ => match parse(args) {
            Ok(request) => send(request),
            Err(message) => {
                eprintln!("yap: {message}\n{USAGE}");
                2
            }
        },
    }
}

fn parse(args: &[String]) -> Result<Request, String> {
    let (command, rest) = args.split_first().ok_or("no command")?;
    let mut words = Vec::new();
    let (mut wait, mut force, mut message, mut commit, mut run) = (false, false, None, None, None);
    let mut rest = rest.iter();
    while let Some(arg) = rest.next() {
        let mut value = |flag: &str| rest.next().cloned().ok_or(format!("{flag} needs a value"));
        match arg.as_str() {
            "--wait" => wait = true,
            "--force" => force = true,
            "--message" | "-m" => message = Some(value(arg)?),
            "--commit" => commit = Some(value(arg)?),
            "--run" => run = Some(value(arg)?),
            flag if flag.starts_with('-') && flag.len() > 1 => return Err(format!("unknown option {flag}")),
            word => words.push(PathBuf::from(word)),
        }
    }
    if message.is_some() && !wait {
        return Err("--message goes with --wait".to_owned());
    }
    let wait = wait.then(|| message.unwrap_or_default());
    let only = |allowed: &[(&str, bool)]| match allowed.iter().find(|(_, given)| *given) {
        Some((flag, _)) => Err(format!("{command} takes no {flag}")),
        None => Ok(()),
    };
    match command.as_str() {
        "open" => {
            only(&[("--commit", commit.is_some()), ("--run", run.is_some()), ("--force", force)])?;
            let [path] = <[PathBuf; 1]>::try_from(words).map_err(|_| "open takes one path".to_owned())?;
            Ok(Request::Open { path, wait })
        }
        "history" => {
            only(&[("--run", run.is_some()), ("--force", force)])?;
            if words.len() > 1 {
                return Err("history takes one path at most".to_owned());
            }
            Ok(Request::History { path: words.pop(), commit, wait })
        }
        "terminal" => {
            only(&[("--commit", commit.is_some()), ("--wait", wait.is_some()), ("--force", force)])?;
            if !words.is_empty() {
                return Err("terminal takes no path: give the command with --run".to_owned());
            }
            Ok(Request::Terminal { run })
        }
        "save" => {
            only(&[("--commit", commit.is_some()), ("--run", run.is_some()), ("--wait", wait.is_some())])?;
            let [path] = <[PathBuf; 1]>::try_from(words).map_err(|_| "save takes one path".to_owned())?;
            Ok(Request::Save { path, force })
        }
        // `yap .`, `yap ~/code/app`, `yap app.yap-workspace`: open it as the Workspace.
        path if Path::new(path).exists() || path.contains('/') || is_workspace_file(Path::new(path)) => {
            let flags = [
                ("--commit", commit.is_some()),
                ("--run", run.is_some()),
                ("--wait", wait.is_some()),
                ("--force", force),
            ];
            only(&flags)?;
            if !words.is_empty() {
                return Err("give one folder or Workspace file".to_owned());
            }
            Ok(Request::Workspace { path: PathBuf::from(path) })
        }
        other => Err(format!("unknown command {other}")),
    }
}

/// Sends `request` to the app and prints what it answered.
fn send(request: Request) -> i32 {
    let here = std::env::current_dir().unwrap_or_default();
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let port = port();
    let mut stream = match connect(port, &request, &here) {
        Ok(stream) => stream,
        Err(e) => return fail(&e),
    };
    let (route, body) = match request {
        Request::Workspace { path } => {
            ("/workspace", serde_json::json!({ "path": text(&server::absolute(&path, &here)) }))
        }
        Request::Save { path, force } => {
            ("/save", in_terminal(serde_json::json!({ "path": text(&server::absolute(&path, &here)), "force": force })))
        }
        Request::Open { path, wait } => {
            let path = server::absolute(&path, &here);
            ("/open", with_wait(in_terminal(serde_json::json!({ "path": text(&path) })), wait))
        }
        Request::History { path, commit, wait } => {
            let mut body = serde_json::json!({ "dir": text(&here) });
            if let Some(path) = path {
                body["path"] = text(&server::absolute(&path, &here)).into();
            }
            if let Some(commit) = commit {
                body["commit"] = commit.into();
            }
            ("/history", with_wait(in_terminal(body), wait))
        }
        Request::Terminal { run } => ("/terminal", in_terminal(serde_json::json!({ "run": run }))),
    };
    match client::post(&mut stream, port, route, &body.to_string()) {
        Ok(printed) => {
            if !printed.is_empty() {
                println!("{printed}");
            }
            0
        }
        Err(ClientError::Refused(message)) => fail(&message),
        Err(e) => fail(&e.to_string()),
    }
}

/// `body` with the Terminal the CLI runs in (`YAP_TERMINAL`): the app acts on that Terminal's
/// window, and the reply bar names the Agent that waits (#20).
fn in_terminal(mut body: serde_json::Value) -> serde_json::Value {
    if let Some(terminal) = std::env::var("YAP_TERMINAL").ok().and_then(|t| t.parse::<u32>().ok()) {
        body["terminal"] = terminal.into();
    }
    body
}

/// `body` with what `--wait` asks for.
fn with_wait(mut body: serde_json::Value, wait: Option<String>) -> serde_json::Value {
    if let Some(message) = wait {
        body["wait"] = true.into();
        body["message"] = message.into();
    }
    body
}

/// The port the app listens on and the CLI connects to: `YAP_PORT` (for tests and a second yap),
/// else the usual one.
pub(crate) fn port() -> u16 {
    std::env::var("YAP_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(server::PORT)
}

/// Connects to the running app, or starts it for `request`, run in `here`, and waits for it to
/// listen.
fn connect(port: u16, request: &Request, here: &Path) -> Result<TcpStream, String> {
    let addr = ("127.0.0.1", port);
    if let Ok(stream) = TcpStream::connect(addr) {
        return Ok(stream);
    }
    let start = start_for(request, here)?;
    launch(&start).map_err(|e| format!("can't start the yap app: {e}"))?;
    let deadline = Instant::now() + LAUNCH_TIMEOUT;
    while Instant::now() < deadline {
        std::thread::sleep(LAUNCH_POLL);
        if let Ok(stream) = TcpStream::connect(addr) {
            return Ok(stream);
        }
    }
    Err(format!("the yap app didn't start listening on port {port}"))
}

/// How the app starts for `request`, run in `here`.
enum Start {
    /// With the Workspace `yap <path>` names, or `here`.
    Workspace(PathBuf),
    /// As the Dock does: every window that was open comes back. `yap open` then shows its file by the
    /// rules for a running yap (#24).
    Windows,
}

/// How the app starts for `request`, run in `here`: what `yap <path>` names, else `here`; for `yap open`,
/// as the Dock does. Checked first, so yap doesn't start only to refuse.
fn start_for(request: &Request, here: &Path) -> Result<Start, String> {
    let there = |path: &PathBuf| server::absolute(path, here);
    let in_here = || Workspace::of_folder(here).map_err(|e| e.to_string());
    match request {
        Request::Workspace { path } => {
            OpenWorkspace::check(&there(path)).map_err(|e| e.to_string())?;
            return Ok(Start::Workspace(there(path)));
        }
        Request::Save { .. } => return Err("yap isn't running, so there's no Workspace to save".to_owned()),
        Request::Open { path, .. } => {
            server::check_file(&there(path))?;
            return Ok(Start::Windows);
        }
        Request::History { path, commit, .. } => {
            let path = path.as_ref().map(there);
            server::check_history(path.as_deref(), commit.as_deref(), Some(here), &in_here()?)?;
        }
        Request::Terminal { .. } => {}
    }
    Ok(Start::Workspace(here.to_path_buf()))
}

/// Starts the app this binary belongs to as `start` says: its macOS bundle through `open`, else the
/// binary itself.
fn launch(start: &Start) -> std::io::Result<()> {
    // Resolves a symlink such as `~/.local/bin/yap`.
    let exe = std::fs::canonicalize(std::env::current_exe()?)?;
    let args: Vec<&std::ffi::OsStr> = match start {
        Start::Workspace(workspace) => vec![crate::WORKSPACE_FLAG.as_ref(), workspace.as_os_str()],
        Start::Windows => vec![crate::LAST_FLAG.as_ref()],
    };
    match exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")) {
        Some(bundle) if cfg!(target_os = "macos") => {
            Command::new("open").arg(bundle).arg("--args").args(args).status().map(drop)
        }
        _ => Command::new(exe)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(drop),
    }
}

/// `yap update`: installs the release this install is offered, and tells a running app, whose menu
/// then offers the restart. Never in a debug build, which doesn't run from an install (ADR 0010).
fn update() -> anyhow::Result<()> {
    anyhow::ensure!(!cfg!(debug_assertions), "this is a dev build, which doesn't update itself");
    let exe = std::env::current_exe().and_then(std::fs::canonicalize).context("can't find the running yap")?;
    let updater = Updater::new(Releases::from_env(), exe);
    let running = updater.running().clone();
    let Some(release) = updater.newer().context("can't look for a newer release")? else {
        println!("yap {running} is up to date");
        return Ok(());
    };
    println!("installing yap {}", release.version);
    updater.install(&release).with_context(|| format!("can't install yap {}", release.version))?;
    println!("updated yap {running} to {}", release.version);
    if client::notify_updated(port(), &release.version.to_string()).is_ok() {
        println!("the running yap app now offers a restart in its menu");
    }
    Ok(())
}

fn fail(message: &str) -> i32 {
    eprintln!("yap: {message}");
    1
}
