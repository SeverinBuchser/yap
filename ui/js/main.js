// The window: the terminal Card, then Viewers around it in a Layout you arrange.

import { h } from "./dom.js";
import { createTerminal } from "./terminal.js";
import { L, start, render, focused, nodeOfCard, closeCard } from "./layout.js";
import { Viewer, openFile, hooks, wireReferences } from "./viewer.js";
import { openPalette, closePalette, paletteOpen } from "./palette.js";
import { showPeek, peekSoon, peekLeave, hidePeek, expandPeek, peekShown } from "./peek.js";

const SPLIT_ICON = (down) => `<svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.3"><rect x="1.5" y="2" width="11" height="10" rx="2"/><path d="${down ? "M1.5 7h11" : "M7 2v10"}"/></svg>`;

/** Split right and down: pick a file, and it opens in a new Card on that side of `card`. */
const splitButtons = (card) => h("div", { class: "splits" },
  h("button", { class: "chip ico", title: "Split right: open a file beside this Card (⌘D)", html: SPLIT_ICON(false), onclick: () => openPalette(nodeOfCard(card), "right") }),
  h("button", { class: "chip ico", title: "Split down: open a file under this Card (⌘⇧D)", html: SPLIT_ICON(true), onclick: () => openPalette(nodeOfCard(card), "bottom") }));

hooks.headButtons = (viewer) => [
  splitButtons(viewer),
  h("button", { class: "chip searchbtn", title: "Open another file here (⌘P)", onclick: () => openPalette(nodeOfCard(viewer)) },
    "⌕", h("span", { class: "lbl" }, "Search files"), h("span", { class: "kbd" }, "⌘P")),
];
L.newViewer = (file) => new Viewer(file);

const terminal = createTerminal({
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
}, (card) => [
  splitButtons(card),
  h("button", { class: "chip openbtn", title: "Open a file (⌘P)", onclick: () => openPalette(nodeOfCard(card)) }, h("span", { class: "kbd" }, "⌘P"), " Open file"),
]);
hooks.terminal = terminal;

function hasViewer() {
  return document.querySelector("#tree .card.viewer") !== null;
}

start(terminal);
render();
wireReferences();
terminal.start((e) => {
  document.getElementById("stage").style.display = "none";
  const error = document.getElementById("error");
  error.style.display = "block";
  error.textContent = `yap: ${e}`;
}).then(() => {
  // The terminal's minimum depends on its font, so it's measured once it's drawn.
  const min = terminal.minimum();
  if (min) { L.termMin = min; render(); }
});

// Keys the window takes before the terminal sees them: ⌘ shortcuts, which a terminal on macOS
// never gets, and, outside the terminal, the Viewer's keys.
addEventListener("keydown", (e) => {
  const inTerminal = e.target.closest?.(".termcard");
  const typing = e.target.closest?.("input, textarea") && !inTerminal;
  const cmd = e.metaKey && !e.ctrlKey && !e.altKey;
  const take = () => { e.preventDefault(); e.stopPropagation(); };
  if (cmd && e.key.toLowerCase() === "p") { take(); hidePeek(); openPalette(focused()); return; }
  if (cmd && e.key.toLowerCase() === "d") { take(); hidePeek(); openPalette(focused(), e.shiftKey ? "bottom" : "right"); return; }
  if (peekShown() && !typing && (e.key === " " || e.key === "Escape")) { take(); if (e.key === " ") expandPeek(); else hidePeek(); return; }
  if (inTerminal || typing || paletteOpen()) return;
  const n = focused();
  if (!n?.card.closable) return;
  if (e.key === "Escape") { take(); closeCard(n); }
  else if (e.key === "Tab") { take(); n.card.nextMode(); }
  else if (e.key === "ArrowLeft" || e.key === "ArrowRight") { take(); n.card.nav(e.key === "ArrowLeft" ? -1 : 1); }
}, true);

// Closing the file search with Esc from anywhere, the terminal included.
addEventListener("keydown", (e) => { if (e.key === "Escape" && paletteOpen()) closePalette(); }, true);
