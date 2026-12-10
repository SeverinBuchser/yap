// The window's Workspace (ADR 0004, ADR 0007), as the page knows it: its Places and the Badges that
// say where a file is from. A file is `{ root, path }`: the root of its Place, and its path in it; a
// file outside the Workspace (#24) has an empty root, and its absolute path.

import { h } from "./dom.js";
import { windowWorkspace } from "./backend.js";

/** How often the page looks for Worktrees and Folders that joined or left. */
const POLL_MS = 4000;

/** The Workspace: its root, your home folder, whether the window has no Workspace (it only shows
 *  files), its name, the Agent a Prompt starts, the font (its size being
 *  Terminals'), the window's zoom in percent, its Theme (`{ name, appearance, colors, variables }`, ADR 0011), its Places (`[{ root, name, badges,
 *  git, worktree }]`), and what a search can be narrowed to (`[{ name, roots }]`). */
export const W = { root: null, home: null, empty: false, name: "", agent: "claude", font: { family: "Menlo", size: 13 }, zoom: 100, places: [], scopes: [], theme: { name: "", appearance: "dark", colors: {}, variables: {} } };

/** The font as CSS takes it, with Menlo where it isn't installed. */
export const fontStack = () => `${JSON.stringify(W.font.family)}, Menlo, ui-monospace, monospace`;

/** Every Place seen so far, by its root: a Viewer keeps its Badge when its Place leaves. */
const seen = new Map();
const listeners = new Set();

/** Calls `fn` whenever the Workspace changes. */
export const onWorkspace = (fn) => listeners.add(fn);

/** Reads the Workspace again. */
export async function refreshWorkspace() {
  const now = await windowWorkspace();
  for (const p of now.places) seen.set(p.root, p);
  const before = JSON.stringify(W);
  Object.assign(W, now);
  if (JSON.stringify(W) !== before) for (const fn of listeners) fn();
}
setInterval(() => { if (document.hasFocus()) refreshWorkspace().catch((e) => console.error("yap:", e)); }, POLL_MS);

/** The Badges of a file in the Place at `root`. */
export const badgesOf = (root) => seen.get(root)?.badges ?? [];
/** The Badges as they follow a file's name: " [c] [fix-login]". */
export const badgeText = (root) => badgesOf(root).map((b) => ` [${b}]`).join("");
/** The Badges as elements. */
export const badgeEls = (root) => badgesOf(root).map((b) => h("span", { class: "place" }, `[${b}]`));
/** Whether the Place at `root` is in git. */
export const inGit = (root) => !!seen.get(root)?.git;
/** The Places with a History, the one it opens on first. */
export const historyPlaces = () => W.places.filter((p) => p.git);

/** Whether `file` is outside the Workspace: it has no Place. */
export const isOutside = (file) => file.root === "";
/** How a file is named in full: its path inside its Place, or for a file outside the Workspace its
 *  full path, with `~` for your home folder. */
export function fileName(file) {
  const home = W.home;
  if (isOutside(file) && home && (file.path === home || file.path.startsWith(`${home}/`))) return `~${file.path.slice(home.length)}`;
  return file.path;
}
