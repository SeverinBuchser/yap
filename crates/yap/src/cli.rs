//! The CLI Agents (and you) drive the running app with (ADR 0005, issue #5): `yap <path>`,
//! `yap open`, `yap terminal` and `yap plugin open` post to its endpoint, `yap plugin
//! install`, `uninstall` and `list` manage the Plugins in yap's own folder (issue #14), starting the app when it isn't
//! running (in a new window for `yap <path>` when another is open, #20), `yap update` installs the newest release (issue #17), and `yap save` saves the Workspace it has open (issue #10); with `--wait` they block until you reply and print the Reply (issue #6).

use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::Context;

use yap_core::client::{self, ClientError, PluginEnd, PluginSignal};
use yap_core::update::{Releases, Updater};
use yap_core::{
    Builtins, CLOSED, OpenWorkspace, PluginError, Plugins, data_folder, is_workspace_file, server, why_settings_ignored,
};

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
       yap terminal [--run <command>]
                                open a Terminal in the Workspace root, running the command
       yap plugin install <folder> [--yes]
                                copy a Plugin into yap's own folder, or update it; asks
                                before installing a Backend, unless --yes
       yap plugin uninstall <name>
                                remove a Plugin
       yap plugin list          show the Plugins yap can open: built in, or installed
       yap plugin open <name> [<file> | --input <json>] [--wait [--message <text>] [--messages]]
                                open the Plugin's Card, with the JSON in the file, or given,
                                as its input; `yap plugin open history` shows the History
       yap plugin send <name or Card id> <message>
                                send every Card of that Plugin in the window, or one Card, a
                                message: JSON, else a string
       yap backend <name>       run a Built-in Plugin's Backend (yap runs it, beside its Card)
       yap update               install the newest release of yap in place of this one
       yap agent-help           print the guide for Agents (the yap skill)
       yap help                 print this
       yap --version            print the version

--wait blocks until you reply on the Card and prints the Reply as JSON:
{\"kind\":\"done\"}, {\"kind\":\"reply\",\"text\":…,\"references\":[…]}, or `Closed: …`.

plugin open --wait blocks until the Plugin responds and prints its response as JSON, or `Closed: …` when
you close the Card; if the command ends first, the Card closes. A Plugin's Card with a prompt bar (the
History's) also takes a Reply, printed as --wait prints it. With --messages, every line on stdin that
is JSON goes to the Plugin as a message, and what the Plugin sends comes out as {\"message\":…} lines,
the response as {\"response\":…}, a Reply as {\"reply\":…}. Quitting yap exits 1.

The History's input is {\"root\":…, \"path\":…, \"commit\":…}, each optional: the checkout, a file to
narrow it to (absolute, or relative to the checkout or else the Workspace root), and a commit to select:
  yap plugin open history --input '{\"path\":\"'\"$PWD\"'/src/auth.rs\",\"commit\":\"3f2a9c1\"}' --wait";

/// A command line the CLI understood.
#[derive(Debug, PartialEq)]
enum Request {
    Workspace { path: PathBuf },
    Save { path: PathBuf, force: bool },
    Open { path: PathBuf, wait: Option<String> },
    Terminal { run: Option<String> },
    PluginOpen { name: String, input: Option<Input>, wait: Option<String>, messages: bool },
    PluginSend { to: String, message: serde_json::Value },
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
        [command, name] if command == "backend" => match yap_core::run_builtin_backend(name) {
            Ok(()) => 0,
            Err(e) => fail(&e.to_string()),
        },
        [command, sub, to, message] if command == "plugin" && sub == "send" => {
            // A message that isn't JSON is sent as a string: `yap plugin send docker refresh`.
            let message = serde_json::from_str(message).unwrap_or_else(|_| serde_json::Value::from(message.as_str()));
            send(Request::PluginSend { to: to.clone(), message })
        }
        [command, sub, ..] if command == "plugin" && sub == "send" => {
            eprintln!("yap: plugin send takes a Plugin's name or a Card's id, and a message\n{USAGE}");
            2
        }
        [command, sub, rest @ ..]
            if command == "plugin" && matches!(sub.as_str(), "install" | "uninstall" | "list") =>
        {
            match manage_plugins(sub, rest) {
                Ok(()) => 0,
                Err(ManageError::Usage(message)) => {
                    eprintln!("yap: {message}\n{USAGE}");
                    2
                }
                Err(ManageError::Failed(message)) => fail(&message),
            }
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
    let (mut wait, mut force, mut message, mut run, mut input) = (false, false, None, None, None);
    let mut messages = false;
    let mut rest = rest.iter();
    while let Some(arg) = rest.next() {
        let mut value = |flag: &str| rest.next().cloned().ok_or(format!("{flag} needs a value"));
        match arg.as_str() {
            "--wait" => wait = true,
            "--force" => force = true,
            "--messages" => messages = true,
            "--message" | "-m" => message = Some(value(arg)?),
            "--input" => input = Some(value(arg)?),
            "--run" => run = Some(value(arg)?),
            flag if flag.starts_with('-') && flag.len() > 1 => return Err(format!("unknown option {flag}")),
            word => words.push(PathBuf::from(word)),
        }
    }
    if message.is_some() && !wait {
        return Err("--message goes with --wait".to_owned());
    }
    if messages && !wait {
        return Err("--messages goes with --wait".to_owned());
    }
    let wait = wait.then(|| message.unwrap_or_default());
    let only = |allowed: &[(&str, bool)]| match allowed.iter().find(|(_, given)| *given) {
        Some((flag, _)) => Err(format!("{command} takes no {flag}")),
        None => Ok(()),
    };
    if messages && command != "plugin" {
        return Err(format!("{command} takes no --messages"));
    }
    if input.is_some() && command != "plugin" {
        return Err(format!("{command} takes no --input"));
    }
    match command.as_str() {
        "plugin" => {
            only(&[("--run", run.is_some()), ("--force", force)])?;
            let mut words = words.into_iter();
            if words.next().as_deref() != Some(Path::new("open")) {
                return Err("plugin takes install, uninstall, list, open or send".to_owned());
            }
            let name =
                words.next().and_then(|n| n.to_str().map(str::to_owned)).ok_or("plugin open takes a Plugin's name")?;
            let file = words.next();
            if words.next().is_some() {
                return Err("plugin open takes a name and a file at most".to_owned());
            }
            let input = match (file, input) {
                (Some(_), Some(_)) => return Err("plugin open takes a file or --input, not both".to_owned()),
                (Some(file), None) => Some(Input::File(file)),
                (None, Some(json)) => {
                    Some(Input::Json(serde_json::from_str(&json).map_err(|e| format!("--input isn't JSON: {e}"))?))
                }
                (None, None) => None,
            };
            Ok(Request::PluginOpen { name, input, wait, messages })
        }
        "open" => {
            only(&[("--run", run.is_some()), ("--force", force)])?;
            let [path] = <[PathBuf; 1]>::try_from(words).map_err(|_| "open takes one path".to_owned())?;
            Ok(Request::Open { path, wait })
        }
        "terminal" => {
            only(&[("--wait", wait.is_some()), ("--force", force)])?;
            if !words.is_empty() {
                return Err("terminal takes no path: give the command with --run".to_owned());
            }
            Ok(Request::Terminal { run })
        }
        "save" => {
            only(&[("--run", run.is_some()), ("--wait", wait.is_some())])?;
            let [path] = <[PathBuf; 1]>::try_from(words).map_err(|_| "save takes one path".to_owned())?;
            Ok(Request::Save { path, force })
        }
        // `yap .`, `yap ~/code/app`, `yap app.yap-workspace`: open it as the Workspace.
        path if Path::new(path).exists() || path.contains('/') || is_workspace_file(Path::new(path)) => {
            let flags = [("--run", run.is_some()), ("--wait", wait.is_some()), ("--force", force)];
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
        Request::PluginOpen { name, input, wait, messages } => {
            return open_plugin(&mut stream, port, &here, &name, input.as_ref(), wait, messages);
        }
        Request::PluginSend { to, message } => {
            ("/plugin/send", in_terminal(serde_json::json!({ "to": to, "message": message })))
        }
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

/// The Plugins yap can open: the Built-in Plugins, and those installed in yap's own folder.
pub(crate) fn plugins() -> Result<Plugins, String> {
    let folder = data_folder(cfg!(debug_assertions), |key| std::env::var(key).ok()).ok_or("HOME isn't set")?;
    Ok(Plugins::in_data_folder(&folder).with_builtins(Builtins::for_build(cfg!(debug_assertions))))
}

/// Why `yap plugin install|uninstall|list` failed.
enum ManageError {
    /// The command line is wrong: say so, and show the usage.
    Usage(String),
    /// The command was right and couldn't be done.
    Failed(String),
}

/// `yap plugin install|uninstall|list`: they change yap's own folder, so they need no running app.
fn manage_plugins(command: &str, args: &[String]) -> Result<(), ManageError> {
    let plugins = plugins().map_err(ManageError::Failed)?;
    match (command, args) {
        ("install", _) => {
            let yes = args.iter().any(|a| a == "--yes");
            let [folder] = args.iter().filter(|a| *a != "--yes").collect::<Vec<_>>()[..] else {
                return Err(ManageError::Usage("plugin install takes one folder, and --yes".to_owned()));
            };
            let installed =
                plugins.install(Path::new(folder), |backend| yes || trust(folder, backend)).map_err(|e| match e {
                    PluginError::Declined(_) => {
                        ManageError::Failed(format!("{e}; yap plugin install --yes installs without asking"))
                    }
                    e => ManageError::Failed(e.to_string()),
                })?;
            let verb = if installed.updated { "updated" } else { "installed" };
            println!("{verb} the Plugin {}", installed.name);
            Ok(())
        }
        ("uninstall", [name]) => {
            plugins.uninstall(name).map_err(|e| ManageError::Failed(e.to_string()))?;
            println!("uninstalled the Plugin {name}");
            Ok(())
        }
        ("list", []) => {
            for plugin in plugins.list() {
                let mut marks = Vec::new();
                if plugin.builtin {
                    marks.push("built in".to_owned());
                }
                if let Some(backend) = &plugin.backend {
                    marks.push(format!("Backend: {backend}"));
                }
                if plugin.settings_ignored {
                    marks.push(format!("its Settings are ignored: {}", why_settings_ignored(&plugin.name)));
                }
                if let Some(problem) = &plugin.problem {
                    marks.push(format!("can't be opened: {problem}"));
                }
                match marks.is_empty() {
                    true => println!("{}", plugin.name),
                    false => println!("{}  ({})", plugin.name, marks.join("; ")),
                }
            }
            Ok(())
        }
        ("uninstall", _) => Err(ManageError::Usage("plugin uninstall takes one name".to_owned())),
        _ => Err(ManageError::Usage("plugin list takes no arguments".to_owned())),
    }
}

/// Asks on the terminal whether to install the Plugin in `folder`, whose Backend runs `backend`: it
/// runs with your rights (ADR 0013). Anything but yes is no, and so is no answer at all.
fn trust(folder: &str, backend: &[String]) -> bool {
    eprintln!("The Plugin in {folder} has a Backend: a program yap runs beside each of its Cards, with your rights.");
    eprintln!("It runs: {}", backend.join(" "));
    eprint!("Install it? [y/N] ");
    let mut answer = String::new();
    // Best effort: an answer that can't be read is no answer.
    let _ = std::io::stdin().read_line(&mut answer);
    matches!(answer.trim().to_lowercase().as_str(), "y" | "yes")
}

/// What a Plugin's Card is opened with.
#[derive(Debug, PartialEq)]
enum Input {
    /// The JSON in a file.
    File(PathBuf),
    /// JSON given with `--input`.
    Json(serde_json::Value),
}

impl Input {
    /// The JSON, read from the file, named from `here`, when it's in one.
    fn read(&self, here: &Path) -> Result<serde_json::Value, String> {
        match self {
            Self::File(file) => read_input(&server::absolute(file, here)),
            Self::Json(json) => Ok(json.clone()),
        }
    }
}

/// The JSON in `file`, which is what a Plugin's `open` gets.
fn read_input(file: &Path) -> Result<serde_json::Value, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("can't read {}: {e}", file.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{} isn't JSON: {e}", file.display()))
}

/// `yap plugin open`: opens the Plugin's Card. With `wait`, holds until the Plugin responds and prints
/// its response, or your Reply, or `Closed: …`. With `messages`, lines of JSON on stdin go to the
/// Plugin, and what it sends comes out as lines.
fn open_plugin(
    stream: &mut TcpStream,
    port: u16,
    here: &Path,
    name: &str,
    input: Option<&Input>,
    wait: Option<String>,
    messages: bool,
) -> i32 {
    let input = match input.map(|input| input.read(here)).transpose() {
        Ok(input) => input.unwrap_or(serde_json::Value::Null),
        Err(e) => return fail(&e),
    };
    let waiting = wait.is_some();
    let body = with_wait(in_terminal(serde_json::json!({ "name": name, "input": input })), wait).to_string();
    if !waiting {
        return match client::post(stream, port, "/plugin/open", &body) {
            Ok(_) => 0,
            Err(e) => fail(&e.to_string()),
        };
    }
    let ended = client::open_plugin(stream, port, &body, |signal| match signal {
        PluginSignal::Opened(id) if messages => {
            std::thread::spawn(move || forward_stdin(port, id));
        }
        PluginSignal::Opened(_) => {}
        PluginSignal::Message(message) if messages => println!("{}", serde_json::json!({ "message": message })),
        // Without `--messages`, only the response is printed.
        PluginSignal::Message(_) => {}
    });
    match ended {
        Ok(PluginEnd::Response(response)) if messages => println!("{}", serde_json::json!({ "response": response })),
        Ok(PluginEnd::Response(response)) => println!("{response}"),
        Ok(PluginEnd::Closed) => println!("Closed: {CLOSED}"),
        Ok(PluginEnd::Reply(reply)) if messages => println!("{}", serde_json::json!({ "reply": reply })),
        Ok(PluginEnd::Reply(reply)) => println!("{reply}"),
        Err(ClientError::Refused(message)) => return fail(&message),
        Err(e) => return fail(&e.to_string()),
    }
    0
}

/// Sends each line of stdin that is JSON to the Plugin of Card `id`, until stdin ends or the Card
/// does. Best effort: a line that isn't JSON, or a Card that has closed, only says so.
fn forward_stdin(port: u16, id: u64) {
    for line in std::io::stdin().lines().map_while(Result::ok) {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(message) = serde_json::from_str::<serde_json::Value>(&line) else {
            eprintln!("yap: a message must be JSON: {line}");
            continue;
        };
        if let Err(e) = client::plugin_message(port, id, &message) {
            eprintln!("yap: {e}");
            return;
        }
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

/// Asks the app that runs already to do what starting yap would: open `folder` as the Workspace,
/// which brings forward its window if it has one, or with none (a launcher, Finder) bring its
/// window forward, or reopen the Workspace closed last. `None` when no app listens, and this one is
/// to start; else the exit code.
pub(crate) fn hand_over(folder: Option<&Path>) -> Option<i32> {
    let port = port();
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    let (route, body) = match folder {
        Some(folder) => ("/workspace", serde_json::json!({ "path": folder.to_string_lossy() })),
        None => ("/reopen", serde_json::json!({})),
    };
    Some(match client::post(&mut stream, port, route, &body.to_string()) {
        Ok(_) => 0,
        Err(e) => fail(&e.to_string()),
    })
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
        Request::PluginOpen { name, input, .. } => {
            plugins()?.load(name).map_err(|e| e.to_string())?;
            if let Some(input) = input {
                input.read(here)?;
            }
            return Ok(Start::Windows);
        }
        Request::PluginSend { .. } => return Err("yap isn't running, so no Plugin's Card is open".to_owned()),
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
