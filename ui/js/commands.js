// Commands (ADR 0019): the things yap does, in one table. ⌘P lists them after a `>`, and keys.js
// runs the one a key is for, so every key yap catches is a Command.

/** What the Commands do in the window, set by main.js: each takes the Card that had Focus. */
export const commandHooks = {};

const run = (name) => (card) => commandHooks[name](card);

/**
 * Every Command: its `name`, as ⌘P lists it; its `key`, as written for macOS (keys.js turns it into
 * this platform's), or a list of keys, the first of which is shown, and a `⌘K ⏎` chord being two;
 * `anyShift` when the key counts with ⇧ held or not; `menu` when macOS's menu catches the key and
 * hands it back, so the page takes it only on Linux; `card`, the kind of Card with Focus it needs,
 * and `applies(card)`, whether it does something there; `opensSearch` when it opens ⌘P, so isn't
 * counted as run recently; and `run(card)`.
 */
export const COMMANDS = [
  { name: "Search files, the History, a Terminal, Plugins", key: "⌘P", opensSearch: true, run: run("search") },
  { name: "Show the Commands", key: "⇧⌘P", opensSearch: true, run: run("commands") },
  { name: "Reload the Workspace's environment", run: run("reloadEnvironment") },
  { name: "Find in the Card", key: "⌘F", run: run("find") },
  { name: "Find in the Workspace", key: "⇧⌘F", run: run("findInWorkspace") },
  { name: "Split right", key: "⌘D", run: run("splitRight") },
  { name: "Split down", key: "⇧⌘D", run: run("splitDown") },
  ...[1, 2, 3, 4, 5, 6, 7, 8].map((n) => ({ name: `Give Focus to Card ${n}`, key: `⌘${n}`, run: () => commandHooks.focusCard(n) })),
  { name: "Give Focus to the last Card", key: "⌘9", run: () => commandHooks.focusCard(null) },
  { name: "Put the cursor in the prompt bar", key: "⌘L", run: run("promptBar") },
  { name: "Keep the Loose Viewer", key: "⌘K ⏎", card: "viewer", applies: (card) => !!card.loose, run: (card) => card.keep() },
  { name: "Zoom in", key: ["⌘+", "⌘="], anyShift: true, run: () => commandHooks.zoom(1) },
  { name: "Zoom out", key: "⌘-", anyShift: true, run: () => commandHooks.zoom(-1) },
  { name: "Reset the zoom", key: "⌘0", anyShift: true, run: () => commandHooks.zoom(0) },
  { name: "Open the Settings", key: "⌘,", run: run("settings") },
  { name: "Close the Card", key: "⌘W", menu: true, run: run("closeCard") },
  { name: "Close the window", key: "⇧⌘W", menu: true, run: run("closeWindow") },
];

/** Whether `command` can run with `card` having Focus: it's window-wide, or `card` is the kind it
 *  needs and it does something there. */
export const applies = (command, card) => !command.card || (card?.kind === command.card && (command.applies?.(card) ?? true));

/** The Commands run since yap started, the latest first. Forgotten when yap restarts (ADR 0019). */
const recent = [];

/** Runs `command` with `card` having Focus. */
export function runCommand(command, card) {
  // Opening ⌘P isn't what you look for in it: the Command you run from it is.
  if (!command.opensSearch) {
    const at = recent.indexOf(command);
    if (at >= 0) recent.splice(at, 1);
    recent.unshift(command);
  }
  command.run(card);
}

/** The Commands that apply with `card` having Focus whose name holds every word of `query`: those
 *  run recently first, the latest first, then the rest in the table's order. */
export function commandsFor(card, query) {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const found = COMMANDS.filter((c) => applies(c, card) && words.every((w) => c.name.toLowerCase().includes(w)));
  const ran = recent.filter((c) => found.includes(c));
  return [...ran, ...found.filter((c) => !ran.includes(c))];
}
