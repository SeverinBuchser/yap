// What the page asks the app for: the Session's Project and the files in it. The core checks every
// path; the page only names files by their Project root and their path inside it.

const { invoke, Channel } = window.__TAURI__.core;

let sessionId = null;

/** Tells the backend which Session the window shows. */
export function useSession(id) {
  sessionId = id;
}

/** The Project the Session is in right now: `{ root }`. */
export const sessionProject = () => invoke("session_project", { id: sessionId });

/** Which of `paths`, as the Session printed them, name files in its Project: `{ root, found }`. */
export const locatePaths = (paths) => invoke("locate_paths", { id: sessionId, paths });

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
