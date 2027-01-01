//! The Terminals' Sessions: the Tauri commands that open them, send them
//! input and Prompts, resize them, reload the Workspace's environment in them, and report what
//! runs in them and their Agent's state.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, State};
use tauri_plugin_clipboard_manager::ClipboardExt;

use yap_core::{Conversation, Overview, Program, Reloaded, Running, Sent, Session, ShellIntegration, Size};

use yap_core::WindowId;
use yap_core::server::App;

use crate::remote::Remote;
use crate::windows::Win;

/// The open Sessions, by the id the page knows them by, which is also their Terminal's
/// `YAP_TERMINAL` and its number in the reply bar ("Terminal 2"), so it counts from 1.
pub(crate) struct Sessions {
    next_id: AtomicU32,
    /// Each Session with the window its Terminal is in.
    open: Mutex<HashMap<u32, (WindowId, Arc<Session>)>>,
}

impl Default for Sessions {
    fn default() -> Self {
        Self { next_id: AtomicU32::new(1), open: Mutex::default() }
    }
}

impl Sessions {
    /// What restarting yap would stop, as `(Terminal number, what runs)`, in Terminal order.
    pub(crate) fn stopping(&self) -> Vec<(u32, String)> {
        let sessions: Vec<_> = self
            .open
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|(id, (_, s))| (*id, Arc::clone(s)))
            .collect();
        let mut stopping: Vec<_> = sessions.iter().filter_map(|(id, s)| Some((*id, s.stops_on_restart()?))).collect();
        stopping.sort();
        stopping
    }

    /// Session `id`, taken out of the map so the lock is held only for the lookup.
    pub(crate) fn get(&self, id: u32) -> Result<Arc<Session>, String> {
        let open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        open.get(&id).map(|(_, session)| Arc::clone(session)).ok_or_else(|| format!("there is no Session {id}"))
    }

    /// The Sessions of the Terminals in `window`, by id.
    fn in_window(&self, window: WindowId) -> Vec<(u32, Arc<Session>)> {
        let open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        open.iter().filter(|(_, (w, _))| *w == window).map(|(id, (_, s))| (*id, Arc::clone(s))).collect()
    }

    /// The window Session `id`'s Terminal is in.
    pub(crate) fn window(&self, id: u32) -> Option<WindowId> {
        self.open.lock().unwrap_or_else(|e| e.into_inner()).get(&id).map(|(window, _)| *window)
    }

    /// Ends the Sessions of the Terminals in `window`, which closed.
    pub(crate) fn close_window(&self, window: WindowId) {
        // Dropping a Session kills its Program, which can take a moment: not under the lock.
        let ended: Vec<_> = {
            let mut open = self.open.lock().unwrap_or_else(|e| e.into_inner());
            let ids: Vec<u32> = open.iter().filter(|(_, (w, _))| *w == window).map(|(id, _)| *id).collect();
            ids.iter().filter_map(|id| open.remove(id)).collect()
        };
        drop(ended);
    }
}

/// How each Session is started: with the shell integration and yap's
/// Claude Code plugin when they're there.
pub(crate) struct Launch {
    pub(crate) integration: Option<ShellIntegration>,
    pub(crate) claude_plugin: Option<PathBuf>,
}

impl Launch {
    /// The user's login shell in `dir`, as Terminal `id`, with the Workspace's `environment`.
    fn program(&self, dir: &Path, id: u32, environment: Vec<(String, String)>) -> Program {
        // yap's own variables go last, over the Workspace's.
        let mut program = Program::login_shell().cwd(dir).environment(environment).env("YAP_TERMINAL", id.to_string());
        if let Some(plugin) = &self.claude_plugin {
            program = program.with_claude_plugin(plugin);
        }
        match &self.integration {
            Some(integration) => program.with_integration(integration),
            None => program,
        }
    }
}

/// A Session's overview, as the page shows it: the Agent's state (`idle`, `working`, `blocked`,
/// `done`, `error`, or `null` without an Agent), what it's blocked on, its message, how many
/// Prompts wait, and whether its shell has yet to load the environment reloaded (ADR 0019).
#[derive(Clone, Serialize)]
pub(crate) struct OverviewInfo {
    state: Option<&'static str>,
    kind: Option<String>,
    message: Option<String>,
    queued: usize,
    reload_waits: bool,
}

impl From<&Overview> for OverviewInfo {
    fn from(overview: &Overview) -> Self {
        let agent = overview.agent.as_ref();
        Self {
            state: agent.map(|a| a.state.name()),
            kind: agent.and_then(|a| a.kind.clone()),
            message: agent.and_then(|a| a.message.clone()),
            queued: overview.queued,
            reload_waits: overview.reload_waits,
        }
    }
}

/// Opens a Session running the user's login shell in `dir`, or in the Workspace root without one or
/// when it's gone, in a grid of `rows` by `cols`, and returns its id. With `conversation`, it
/// resumes that Conversation; with `run`, the shell runs that command line at its first prompt,
/// and with `hears` too, the Plugin's Backend that asked for the Terminal hears when it ends;
/// with `prompt`, it starts the default Agent with that Prompt. Output goes to `output` as raw
/// bytes, each new overview to `overview`, and `ended` gets the exit code (or `null`) once the Program
/// exits; the page then closes its Terminal.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn open_session(
    sessions: State<'_, Arc<Sessions>>,
    window: Win,
    remote: State<'_, Arc<Remote>>,
    rows: u16,
    cols: u16,
    dir: Option<PathBuf>,
    conversation: Option<Conversation>,
    run: Option<String>,
    hears: Option<u64>,
    prompt: Option<String>,
    output: Channel<InvokeResponseBody>,
    overview: Channel<OverviewInfo>,
    ended: Channel<Option<u32>>,
) -> Result<u32, String> {
    let id = sessions.next_id.fetch_add(1, Ordering::Relaxed);
    let (environment, problems) = window.open.environment();
    for problem in problems {
        remote.notice(window.id, problem);
    }
    let workspace = window.workspace();
    let dir = dir.filter(|dir| dir.is_dir()).unwrap_or_else(|| workspace.root().to_path_buf());
    let program = window.launch.program(&dir, id, environment);
    let session = Session::start(
        &program,
        Size { rows, cols },
        // Raw bytes, not JSON: Claude Code redraws often, and xterm.js reassembles UTF-8 split
        // across chunks itself.
        move |bytes| {
            // Best effort: the page is gone only while the app is quitting.
            let _ = output.send(InvokeResponseBody::Raw(bytes.to_vec()));
        },
        move |code| {
            // Best effort: the page is gone only while the app is quitting.
            let _ = ended.send(code);
        },
    )
    .map_err(|e| e.to_string())?;
    session.on_overview(move |s| {
        // Best effort: the page is gone only while the app is quitting.
        let _ = overview.send(OverviewInfo::from(s));
    });
    if let Some(conversation) = conversation {
        session.resume(&conversation);
    }
    if let Some(run) = run.filter(|r| !r.trim().is_empty()) {
        remote.plugins().run_in_terminal(&session, &run, hears);
    }
    if let Some(prompt) = prompt.filter(|p| !p.trim().is_empty()) {
        session.start_agent(&prompt, &window.open.settings().default_agent);
    }
    sessions.open.lock().unwrap_or_else(|e| e.into_inner()).insert(id, (window.id, Arc::new(session)));
    Ok(id)
}

/// Ends Session `id`, killing its Program. Closing one that already ended does nothing.
#[tauri::command]
pub(crate) fn close_session(sessions: State<'_, Arc<Sessions>>, id: u32) {
    // Dropping it kills the Program; its `ended` channel reports that as usual.
    sessions.open.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
}

/// What runs in a Session, as the page names it: `kind` is `prompt` (a shell at its prompt, with
/// integration), `shell` (one without), `agent` or `program`.
#[derive(Serialize)]
pub(crate) struct RunningInfo {
    kind: &'static str,
    name: String,
}

/// The Working directory of Session `id`'s Program right now, so the prompt bar's select can tell
/// Terminals apart. `null` when the OS won't say.
#[tauri::command]
pub(crate) async fn session_dir(sessions: State<'_, Arc<Sessions>>, id: u32) -> Result<Option<String>, String> {
    Ok(sessions.get(id)?.working_dir().map(|dir| dir.display().to_string()))
}

/// What runs in Session `id` right now, so the prompt bar can say what ⏎ does. `null` when the OS
/// won't say.
#[tauri::command]
pub(crate) async fn session_running(
    sessions: State<'_, Arc<Sessions>>,
    id: u32,
) -> Result<Option<RunningInfo>, String> {
    let running = sessions.get(id)?.running();
    Ok(running.map(|r| {
        let kind = match &r {
            Running::Prompt { .. } => "prompt",
            Running::Shell { .. } => "shell",
            Running::Agent { .. } => "agent",
            Running::Program { .. } => "program",
        };
        RunningInfo { kind, name: r.name().to_owned() }
    }))
}

/// What became of a Prompt, as the page names it: `kind` is `sent`, `started`, `typing`, `queued`
/// or `no_integration`, and `name` the Agent, shell or Program it's about.
#[derive(Serialize)]
pub(crate) struct SentInfo {
    kind: &'static str,
    name: String,
}

/// Sends `text` as a Prompt to Session `id` (see `Session::send_prompt`).
#[tauri::command]
pub(crate) async fn send_prompt(
    sessions: State<'_, Arc<Sessions>>,
    window: Win,
    id: u32,
    text: String,
) -> Result<SentInfo, String> {
    let session = sessions.get(id)?;
    let agent = window.open.settings().default_agent;
    // The shell may take a moment to answer the send key: off the main thread.
    let sent = tauri::async_runtime::spawn_blocking(move || session.send_prompt(&text, &agent))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    let (kind, name) = match sent {
        Sent::Typed { agent } => ("sent", agent),
        Sent::Started { agent } => ("started", agent),
        Sent::Typing { shell } => ("typing", shell),
        Sent::Queued { behind } => ("queued", behind),
        Sent::NoIntegration { shell } => ("no_integration", shell),
    };
    Ok(SentInfo { kind, name })
}

/// Drops the Prompts waiting in Session `id`'s queue.
#[tauri::command]
pub(crate) fn cancel_queue(sessions: State<'_, Arc<Sessions>>, id: u32) -> Result<(), String> {
    sessions.get(id)?.cancel_queue();
    Ok(())
}

/// Tells Session `id` you've seen its Terminal: a done Agent turns idle.
#[tauri::command]
pub(crate) fn seen_session(sessions: State<'_, Arc<Sessions>>, id: u32) -> Result<(), String> {
    sessions.get(id)?.seen();
    Ok(())
}

/// Sends what the user typed or pasted to Session `id`. `binary` input (some mouse reports)
/// carries one byte per character, as xterm.js's `onBinary` gives it.
///
/// Sync, so commands run in the order the page sent them: async ones may overtake each other and
/// scramble fast typing. It doesn't block, because `Session::write` only queues.
#[tauri::command]
pub(crate) fn write_session(
    sessions: State<'_, Arc<Sessions>>,
    id: u32,
    data: String,
    binary: bool,
) -> Result<(), String> {
    let bytes: Vec<u8> = if binary {
        // Each char is one byte by xterm.js's contract; truncating is what it expects.
        data.chars().map(|c| c as u8).collect()
    } else {
        data.into_bytes()
    };
    sessions.get(id)?.write(&bytes).map_err(|e| e.to_string())
}

/// Puts on the clipboard what a Program copied through its Terminal: `sequence` is its OSC 52, without
/// the number. What isn't text for the clipboard is ignored.
#[tauri::command]
pub(crate) async fn copy_from_session(app: AppHandle, sequence: String) -> Result<(), String> {
    let Some(text) = yap_core::copied_text(&sequence) else { return Ok(()) };
    app.clipboard().write_text(text).map_err(|e| format!("can't copy: {e}"))
}

/// Tells Session `id` the page now fits `rows` by `cols`.
#[tauri::command]
pub(crate) fn resize_session(sessions: State<'_, Arc<Sessions>>, id: u32, rows: u16, cols: u16) -> Result<(), String> {
    sessions.get(id)?.resize(Size { rows, cols }).map_err(|e| e.to_string())
}

/// For each of `paths`, as Session `id` printed them, the file it names in the Workspace, as the
/// root of its Place and its path in it, else `None`. Relative paths resolve against the Session's
/// own Working directory (ADR 0004). The page uses it to turn paths in the terminal into links.
#[tauri::command]
pub(crate) async fn locate_paths(
    sessions: State<'_, Arc<Sessions>>,
    window: Win,
    id: u32,
    paths: Vec<String>,
) -> Result<Vec<Option<(PathBuf, String)>>, String> {
    let dir = sessions.get(id)?.working_dir().ok_or("can't tell which folder the Session is in")?;
    Ok(paths.iter().map(|printed| window.workspace().locate(printed, &dir)).collect())
}

/// How a Terminal took the environment reloaded, as the page names it: `state` is `loaded`,
/// `waits` (for its shell's next prompt) or `unreachable` (no shell integration), and `name` what
/// runs in it.
#[derive(Serialize)]
pub(crate) struct ReloadInfo {
    terminal: u32,
    state: &'static str,
    name: Option<String>,
}

/// Reloads the Workspace's environment in every Terminal of the window (ADR 0019): reads the
/// Workspace file's variables and its env file again, and hands them to each Terminal's shell. Says
/// how each took it, in Terminal order.
#[tauri::command]
pub(crate) async fn reload_environment(
    sessions: State<'_, Arc<Sessions>>,
    window: Win,
    remote: State<'_, Arc<Remote>>,
) -> Result<Vec<ReloadInfo>, String> {
    let (environment, problems) = window.open.environment();
    for problem in problems {
        remote.notice(window.id, problem);
    }
    let environment = Arc::new(environment);
    let mut terminals = sessions.in_window(window.id);
    terminals.sort_by_key(|(id, _)| *id);
    // A shell at its prompt takes a moment to load them: all at once, off the main thread.
    let reloading: Vec<_> = terminals
        .into_iter()
        .map(|(id, session)| {
            let environment = Arc::clone(&environment);
            (id, tauri::async_runtime::spawn_blocking(move || session.reload_environment(&environment)))
        })
        .collect();
    let mut reloaded = Vec::new();
    for (terminal, reloading) in reloading {
        let (state, name) = match reloading.await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())? {
            Reloaded::Loaded => ("loaded", None),
            Reloaded::Waits { name } => ("waits", Some(name)),
            Reloaded::Unreachable { name } => ("unreachable", Some(name)),
        };
        reloaded.push(ReloadInfo { terminal, state, name });
    }
    Ok(reloaded)
}
