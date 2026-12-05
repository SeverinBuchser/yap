// The window: a title bar with the search, and Cards in a Layout you arrange: Terminals, Viewers,
// the History and Searches.

import { h, base, toast } from "./dom.js";
import { createTerminal } from "./terminal.js";
import { L, start, render, refresh, focused, nodeOfCard, closeCard, addCard, replaceCard, leaves, lastUsed, touch } from "./layout.js";
import { Viewer, openFile, hooks, wireReferences } from "./viewer.js";
import { Search } from "./search.js";
import { History } from "./history.js";
import { splitButton, closeFan, fanOpen } from "./splitmenu.js";
import { openPalette, closePalette, paletteOpen } from "./palette.js";
import { showPeek, peekSoon, peekLeave, hidePeek, expandPeek, peekShown } from "./peek.js";
import { HISTORY, search } from "./icons.js";

const { invoke } = window.__TAURI__.core;

const terminals = () => leaves(L.root).filter((l) => l.card.kind === "terminal");
/** The Terminal used last: prompts go there, and new Terminals start in its folder. */
const lastTerminal = () => lastUsed("terminal")?.card ?? null;

// ---------- Cards ----------
/** Adds a Search on side `zone` of `card`: what's picked in it takes its place. */
function addSearch(card, zone) {
  hidePeek();
  const searching = new Search(card.root(), zone);
  addCard(searching, { beside: nodeOfCard(card), zone });
  // At once, so what's typed right after picking a side lands in it.
  searching.focus();
}

/** Shows the History of the Project at `root`, narrowed to `filter` (a path) when given: in the
 *  History Card of that Project if there is one, else in a new Card. */
function openHistory(root, { filter = null } = {}) {
  const shown = leaves(L.root).find((l) => l.card.kind === "history" && l.card.rootPath === root);
  if (shown) {
    shown.card.show(filter);
    touch(shown.id);
    return;
  }
  addCard(new History(root, { filter }));
}

/** A new Terminal, its shell starting in the folder of the Terminal used last. Not started yet:
 *  `startTerminal` once it's on screen. */
const newTerminal = () => createTerminal(terminalHooks, (card) => hooks.headButtons(card), { near: lastTerminal()?.id ?? null });

/** Starts `card`'s Session. Without one, the first Terminal shows why instead of the window. */
function startTerminal(card, first = false) {
  return card.start((e) => {
    if (first) {
      document.getElementById("stage").style.display = "none";
      const error = document.getElementById("error");
      error.style.display = "block";
      error.textContent = `yap: ${e}`;
    } else {
      toast(`Can't start a Terminal: ${e}`);
      closeCard(nodeOfCard(card));
    }
  });
}

/** Opens a view picked in ⌘P's search in a new Card. */
function openView(view, root) {
  if (view === "history") openHistory(root);
  else { const card = newTerminal(); addCard(card); startTerminal(card); }
}

hooks.headButtons = (card) => [
  card.kind === "viewer" || card.kind === "terminal" ? h("button", {
    class: "chip ico", html: HISTORY,
    title: card.kind === "viewer" ? `The History of ${base(card.file.path)}` : "The History",
    onclick: () => card.root().then((root) => openHistory(root, { filter: card.kind === "viewer" ? card.file.path : null })),
  }) : "",
  splitButton(card, addSearch),
];
hooks.terminal = lastTerminal;
hooks.replaceWith = (node, what) => {
  if (what.file) { replaceCard(node, new Viewer(what.file)); return; }
  if (what.view === "history") { replaceCard(node, new History(what.root)); return; }
  const card = newTerminal();
  replaceCard(node, card);
  startTerminal(card);
};
L.newViewer = (file) => new Viewer(file);

const terminalHooks = {
  // Hovering a path peeks at it while no Viewer is open; with one, a click opens it there.
  hover: (file, event) => { if (!hasViewer()) peekSoon(file, event); },
  leave: () => peekLeave(),
  click: (file, event) => {
    if (event.metaKey) { hidePeek(); openFile(file, { newCard: true }); }
    else if (event.detail >= 2) { hidePeek(); openFile(file); }
    else if (hasViewer()) openFile(file);
    else showPeek(file, { x: event.clientX, y: event.clientY }, true);
  },
  dragStart: () => hidePeek(),
  // A Terminal whose Program exited closes; yap quits with the last one.
  ended: (card) => {
    const n = nodeOfCard(card);
    if (!n) return;
    if (terminals().length <= 1) invoke("quit");
    else closeCard(n);
  },
  canClose: () => terminals().length > 1,
  renamed: () => refresh(),
};

function hasViewer() {
  return document.querySelector("#tree .card.viewer") !== null;
}

// ---------- the title bar ----------
let shownTitle = null;
/** Keeps the title (the bar's, and the window's in the Dock and the window list) on the Terminal
 *  used last, and ✕ off the last Terminal. */
L.onChange = () => {
  for (const t of terminals()) t.card.paintClose();
  const title = lastTerminal()?.windowTitle() || "yap";
  if (title === shownTitle) return;
  shownTitle = title;
  document.getElementById("wintitle").textContent = title;
  window.__TAURI__.window.getCurrentWindow().setTitle(title).catch(() => {});
};

/** Opens ⌘P's search over the Project of the Card used last. */
function openSearch() {
  hidePeek();
  closeFan(true);
  const card = focused()?.card ?? lastTerminal();
  openPalette(card.root(), openView);
}
document.querySelector("#titlebar .barsearch").innerHTML = search(15);
document.querySelector("#titlebar .barsearch").addEventListener("click", openSearch);

// ---------- start ----------
const first = newTerminal();
start(first);
render();
wireReferences();
startTerminal(first, true).then(() => {
  // A Terminal's minimum depends on its font, so it's measured once one is drawn.
  const min = first.minimum();
  if (min) { L.termMin = min; render(); }
});

// Keys the window takes before a Terminal sees them: ⌘ shortcuts, which a terminal on macOS never
// gets, and, outside the Terminals, the keys of the Card used last.
addEventListener("keydown", (e) => {
  const inTerminal = e.target.closest?.(".termcard");
  const typing = e.target.closest?.("input, textarea") && !inTerminal;
  const cmd = e.metaKey && !e.ctrlKey && !e.altKey;
  const take = () => { e.preventDefault(); e.stopPropagation(); };
  if (cmd && e.key.toLowerCase() === "p") { take(); openSearch(); return; }
  if (cmd && e.key.toLowerCase() === "d") {
    take();
    const n = focused();
    if (n) { closePalette(); closeFan(true); addSearch(n.card, e.shiftKey ? "bottom" : "right"); }
    return;
  }
  if (e.key === "Escape" && fanOpen()) { take(); closeFan(); return; }
  if (peekShown() && !typing && (e.key === " " || e.key === "Escape")) { take(); if (e.key === " ") expandPeek(); else hidePeek(); return; }
  if (inTerminal || typing || paletteOpen()) return;
  if (focused()?.card.onKey?.(e)) take();
}, true);

// Closing the search with Esc from anywhere, a Terminal included.
addEventListener("keydown", (e) => { if (e.key === "Escape" && paletteOpen()) closePalette(); }, true);
