// What the page asks the app for: the window's Project, the files in it, and its History; Prompts
// and Replies for Agents; and what the CLI asks the window to show. The core checks every path;
// the page only names files by their Project root and their path inside it.

const { invoke, Channel } = window.__TAURI__.core;

let project = null;
/** The window's Project (ADR 0004), read once: `{ root, agent }`, `agent` being the one a Prompt
 *  starts at a shell's prompt. */
export const windowProject = () => (project ??= invoke("window_project"));

/** The root of the window's Project. */
export const projectRoot = () => windowProject().then((p) => p.root);

/** Which of `paths`, as Session `id` printed them, name files in the Project: for each, its path
 *  there, or null. */
export const locatePaths = (id, paths) => invoke("locate_paths", { id, paths });

/** What runs in Session `id`: `{ kind, name }`, kind being "prompt" (a shell at its prompt),
 *  "shell" (one without integration), "agent" or "program"; or null. */
export const sessionRunning = (id) => invoke("session_running", { id });

/** Sends `text` as a Prompt to Session `id`: `{ kind, name }`, kind being "sent", "started",
 *  "typing", "queued" or "no_integration". */
export const sendPrompt = (id, text) => invoke("send_prompt", { id, text });

/** Drops the Prompts waiting in Session `id`'s queue. */
export const cancelQueue = (id) => invoke("cancel_queue", { id });

/** Tells Session `id` its Terminal was seen: a done Agent turns idle. */
export const seenSession = (id) => invoke("seen_session", { id });

/** Answers the Agent waiting with `id`: `text` and `references` (`[{ path, lines, quote,
 *  commit }]`), or Done when both are empty. */
export const replyWait = (id, text, references) => invoke("reply_wait", { id, text, references });

/** Ends the wait `id`: its Card was closed without a Reply. */
export const closeWait = (id) => invoke("close_wait", { id });

/** Shows a system notification. */
export const notify = (title, body) => invoke("notify", { title, body }).catch((e) => console.error("yap:", e));

/** Calls `onRequest(request)` with each Card the CLI asks for: `{ kind: "file", path, wait }`,
 *  `{ kind: "history", path, commit, wait }` or `{ kind: "terminal", run }`, `wait` being
 *  `{ id, terminal, message }` or null. */
export function listenRemote(onRequest) {
  const requests = new Channel();
  requests.onmessage = onRequest;
  invoke("listen_remote", { requests }).catch((e) => console.error("yap: can't hear the CLI:", e));
}

/** Every file in the Project at `root`: `[{ path, change }]`. */
export const projectFiles = (root) => invoke("project_files", { root });

/** A file of a Project as Viewers show it. */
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

/** Reads the file at `path` in the Project at `root`, with its Change and, when it has one, its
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

/** Calls `onChange` whenever the file at `path` in the Project at `root` changes on disk. Returns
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

/** The commits of the Project at `root`, newest first: `[{ hash, short, author, date, subject,
 *  body, refs, root }]`. With `path`, only those that changed it. */
export const projectLog = (root, path = null) => invoke("project_log", { root, path });

/** The files commit `hash` changed: `[{ path, change, lines: [added, removed] | null }]`. */
export const commitFiles = (root, hash) => invoke("commit_files", { root, hash });

/** The uncommitted Changes, as `commitFiles` gives a commit's. */
export const uncommittedFiles = (root) => invoke("uncommitted_files", { root });

/** The branch checked out in the Project at `root`, or null. */
export const projectBranch = (root) => invoke("project_branch", { root });

/** The file at `path` before and after commit `hash`, as Viewers' views take it: `{ path, text,
 *  originalText, binary, change }`. */
export async function readCommitFile(root, hash, path, change) {
  const [after, before] = await Promise.all([
    change === "deleted" ? new Uint8Array() : invoke("read_at", { root, hash, path }).then((b) => new Uint8Array(b)),
    change === "added" ? new Uint8Array() : invoke("read_before", { root, hash, path }).then((b) => new Uint8Array(b)),
  ]);
  const decode = (b) => new TextDecoder().decode(b);
  const binary = [after, before].some((b) => b.subarray(0, 8000).includes(0));
  return { root, path, change, bytes: after, binary, text: decode(after), originalText: decode(before) };
}
