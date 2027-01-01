// What the page asks the app for: the window's Workspace, the files in it, and its History; Prompts
// and Replies for Agents; and what the CLI asks the window to show. The core checks every path;
// the page only names files by the root of their Place and their path inside it.

const { invoke, Channel } = window.__TAURI__.core;

/** The window's Workspace, as `W` in workspace.js holds it. */
export const windowWorkspace = () => invoke("window_workspace");

/** The Layout the Workspace had when it was last open, as `save()` in layout.js gives it, or null. */
export const savedLayout = () => invoke("saved_layout");

/** Takes the Layout as it is now, to be saved. */
export const saveLayout = (layout) => invoke("save_layout", { layout });

/** Zooms the window `steps` steps in (out, when negative), or back to the Settings' zoom when 0. */
export const zoom = (steps) => invoke("zoom", { steps });


/** Opens your settings file ("you"), or the window's Workspace file ("workspace"), in the system's text editor. */
export const editSettings = (scope = "you") => invoke("edit_settings", { scope });

/** Opens `link`, a link to the web, in the default browser. */
export const openLink = (link) => invoke("open_link", { link });

/** Logs `problem`, with the time, in `problems.log` in yap's own folder: what only the page can see go
 *  wrong, as an installed yap has no console to read. */
export const noteProblem = (problem) =>
  invoke("note_problem", { problem: `${new Date().toISOString()} ${problem}` }).catch((e) => console.error("yap:", e));

/** What the Settings Card shows: `{ settings: [{ key, description, default, you_only }], you, workspace, themes, default_light, default_dark }`, each scope with `theme_in_use`,
 *  `you` and `workspace` (null without a Workspace file) being `{ file, error, values: [{ key, value, shown,
 *  problem, overridden }] }`, and each Theme `{ name, appearance, colors }`. */
export const settingsView = () => invoke("settings_view");

/** Sets the Setting `key` in the file of `scope` ("you" or "workspace") to `value`, or removes it when
 *  `value` is null. The core checks it: this fails with what's wrong. */
export const changeSetting = (scope, key, value) => invoke("change_setting", { scope, key, value });

/** Removes every Setting from the file of `scope`. */
export const resetSettings = (scope) => invoke("reset_settings", { scope });

/** The font families installed here, for suggestions. */
export const installedFonts = () => invoke("installed_fonts");

/** Which of `paths`, as Session `id` printed them, name files in the Workspace: for each,
 *  `{ root, path }`, or null. */
export const locatePaths = (id, paths) => invoke("locate_paths", { id, paths }).then((found) => found.map((f) => f && { root: f[0], path: f[1] }));

/** The file at `path`, seen from the Place at `root`, as `{ root, path }`: in the Place it belongs
 *  to, which may be another one. Fails for a file outside the Workspace. */
export const resolveFile = (root, path) => invoke("resolve_file", { root, path }).then((f) => ({ root: f[0], path: f[1] }));

/** The path of each of `files` (`[{ root, path }]`) as an Agent can open it: the one in Session
 *  `session`, or, with `fresh`, one in a new Terminal. */
export const referencePaths = (files, { session = null, fresh = false } = {}) => (files.length ? invoke("reference_paths", { session, fresh, files }) : Promise.resolve([]));

/** Puts on the clipboard what a Program copied through its Terminal: `sequence` is its OSC 52. */
export const copyFromSession = (sequence) => invoke("copy_from_session", { sequence });

/** What runs in Session `id`: `{ kind, name }`, kind being "prompt" (a shell at its prompt),
 *  "shell" (one without integration), "agent" or "program"; or null. */
export const sessionRunning = (id) => invoke("session_running", { id });
/** The Working directory of Session `id`'s Program right now, or null. */
export const sessionDir = (id) => invoke("session_dir", { id });

/** Sends `text` as a Prompt to Session `id`: `{ kind, name }`, kind being "sent", "started",
 *  "typing", "queued" or "no_integration". */
export const sendPrompt = (id, text) => invoke("send_prompt", { id, text });

/** Drops the Prompts waiting in Session `id`'s queue. */
export const cancelQueue = (id) => invoke("cancel_queue", { id });

/** Tells Session `id` its Terminal was seen: a done Agent turns idle. */
export const seenSession = (id) => invoke("seen_session", { id });

/** Reloads the Workspace's environment in every Terminal of the window (ADR 0019): `[{ terminal,
 *  state, name }]`, `state` being `loaded`, `waits` (for its next prompt, `name` running) or
 *  `unreachable` (`name` has no shell integration). */
export const reloadEnvironment = () => invoke("reload_environment");

/** Answers the Agent waiting with `id`: `text` and `references` (`[{ path, lines, quote,
 *  commit }]`), or Done when both are empty. */
export const replyWait = (id, text, references) => invoke("reply_wait", { id, text, references });

/** Ends the wait `id`: its Card was closed without a Reply. */
export const closeWait = (id) => invoke("close_wait", { id });

/** A Plugin's `send(message)`, for its Card `id`'s Backend, else the command waiting on it (fails
 *  when neither is there). */
export const pluginSend = (id, message) => invoke("plugin_send", { id, message });

/** A Plugin's `respond(response)`: the command waiting on its Card `id` prints it. */
export const pluginRespond = (id, response) => invoke("plugin_respond", { id, response });

/** Tells the command waiting on Plugin's Card `id` that you closed it without a response; its
 *  Backend stops. */
export const pluginClose = (id) => invoke("plugin_close", { id });

/** Closes this window (#33). */
export const closeWindow = () => invoke("close_window").catch((e) => console.error("yap:", e));

/** The Frontend of Plugin's Card `id` loaded: its Backend, if it has one, starts. */
export const pluginReady = (id) => invoke("plugin_ready", { id });
/** The window's Workspace changed: Plugin's Card `id`'s Backend hears it, from the core (ADR 0016). */
export const pluginWorkspace = (id) => invoke("plugin_workspace", { id });
/** An Action that reuses gave Plugin's Card `id` its `input` (ADR 0017): its Backend reads it as
 *  `{"from":"action"}`. */
export const pluginAction = (id, input) => invoke("plugin_action", { id, input });

/** The Plugins that can be opened, for the Search, ⌘P and the Actions: `[{ name, builtin, actions }]`. */
export const pluginList = () => invoke("plugin_list");

/** Opens a Card of Plugin `name` in this window with `input`, no command waiting on it: `{ id,
 *  name, page, input, comes_back }`. */
export const openPluginCard = (name, input = null) => invoke("open_plugin_card", { name, input });

/** Installs the release the notice at the foot of the window offers. */
export const installUpdate = () => invoke("install_update").catch((e) => console.error("yap:", e));

/** Restarts into the update that is installed, asking first when that would stop work. */
export const restartUpdate = () => invoke("restart_update").catch((e) => console.error("yap:", e));

/** Restarts into the update that is installed, without asking. */
export const restartAnyway = () => invoke("restart_anyway").catch((e) => console.error("yap:", e));

/** Shows a system notification. */
export const notify = (title, body) => invoke("notify", { title, body }).catch((e) => console.error("yap:", e));

/** Calls `onRequest(request)` with each thing to show: `{ kind: "notice", text }` to tell you,
 *  `{ kind: "workspace" }` when the Workspace or the Settings changed, `{ kind: "update", state, version,
 *  message }` as self-update moves along, `{ kind: "confirm_restart", text }` when a restart would stop work, and the Cards the CLI asks for: `{ kind: "file", root, path, wait }`
 *  or `{ kind: "terminal", run, hears }`, `wait` being `{ id, terminal, message }` or null; and a Plugin's
 *  Card: `{ kind: "plugin", id, name, page, input, comes_back, prompt_bar, wait, settings }`, then
 *  `{ kind: "plugin_message", id, message }` from its command or Backend, `{ kind: "plugin_settings", id, values }` when its settings change, `{ kind: "plugin_close", id }` when
 *  its command has gone or its Backend ended it, and `{ kind: "plugin_failed", id, why }` when its Backend failed. */
export function listenRemote(onRequest) {
  const requests = new Channel();
  requests.onmessage = onRequest;
  invoke("listen_remote", { requests }).catch((e) => console.error("yap: can't hear the CLI:", e));
}

/** Every file in the Workspace: `[{ root, path, change }]`. */
export const workspaceFiles = () => invoke("workspace_files");

/** Finds `text` in the Workspace's files, or in the Places at `roots` only: `{ files: [{ root, path,
 *  change, matches: [{ line, start, end, before, text, after }] }], more }`. */
export const findText = (text, { matchCase, regex }, roots) => invoke("find_text", { text, matchCase, regex, roots });

/** A file as Viewers show it. */
export class FileData {
  constructor(root, path, bytes, original, change) {
    Object.assign(this, { root, path, bytes, original, change });
  }

  /** The file as text (UTF-8, with any broken bytes replaced). */
  get text() {
    return (this._text ??= new TextDecoder().decode(this.bytes));
  }

  /** The file as last committed, as text, or "" when it wasn't. */
  get originalText() {
    return (this._originalText ??= this.original ? new TextDecoder().decode(this.original) : "");
  }

  /** Whether it looks like a binary file: a NUL byte near the start, as git decides. */
  get binary() {
    return this.bytes.subarray(0, 8000).includes(0);
  }
}

/** Reads the file at `path` in the Place at `root`, with its Change and, when it has one, its
 *  last committed version. */
export async function readFile(root, path) {
  const [bytes, change] = await Promise.all([
    invoke("read_file", { root, path }).then((b) => new Uint8Array(b)),
    invoke("file_change", { root, path }),
  ]);
  const original = change ? new Uint8Array(await invoke("read_original", { root, path })) : null;
  return new FileData(root, path, bytes, original, change);
}

// One channel for the whole window, and listeners per file, so two Viewers of one file share a
// watch.
const listeners = new Map();
let changes = null;
const key = (root, path) => `${root}\n${path}`;

/** Calls `onChange` whenever the file at `path` in the Place at `root` changes on disk. Returns
 *  a function that stops it. */
export function watchFile(root, path, onChange) {
  if (!changes) {
    changes = new Channel();
    changes.onmessage = ({ root, path }) => listeners.get(key(root, path))?.forEach((fn) => fn());
    invoke("watch_files", { changes }).catch((e) => console.error("yap: can't watch files:", e));
  }
  const k = key(root, path);
  if (!listeners.has(k)) listeners.set(k, new Set());
  listeners.get(k).add(onChange);
  invoke("watch_file", { root, path }).catch((e) => console.error("yap:", e));
  return () => {
    listeners.get(k)?.delete(onChange);
    if (!listeners.get(k)?.size) listeners.delete(k);
    invoke("unwatch_file", { root, path }).catch((e) => console.error("yap:", e));
  };
}


