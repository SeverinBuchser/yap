// The window: a title bar with the search, and Cards in a Layout you arrange: Terminals, Viewers,
// Searches, the Find Card, the Settings Card and Plugins' Cards, the History's among them. It shows what the CLI asks for (ADR 0005), keeps the Target, and tells
// you when an Agent is done or blocked where you can't see it.

import { notice } from "./dom.js";
import { createTerminal, stateDot, stateTitle } from "./terminal.js";
import { L, start, save, render, refresh, focused, nodeOfCard, closeCard, onlySearchLeft, addCard, replaceCard, leaves, lastUsed, touch, giveFocus } from "./layout.js";
import { Viewer, openFile, hooks } from "./viewer.js";
import { barHooks, paintBars, addWait, wireReferences, focusBar } from "./promptbar.js";
import { Search } from "./search.js";
import { FindCard } from "./findcard.js";
import { SettingsCard } from "./settings.js";
import { PluginCard, pluginCard } from "./plugincard.js";
import { splitButton, closeFan, fanOpen } from "./splitmenu.js";
import { openPalette, closePalette, paletteOpen } from "./palette.js";
import { openFind, findKey, checkFind, selectedText } from "./find.js";
import { showPeek, peekSoon, peekLeave, hidePeek, expandPeek, peekShown } from "./peek.js";
import { listenRemote, seenSession, notify, zoom, savedLayout, saveLayout, closeWindow, pluginList } from "./backend.js";
import { W, fontStack, onWorkspace, refreshWorkspace } from "./workspace.js";
import { search } from "./icons.js";
import { actionButtons, setActions } from "./actions.js";
import { showUpdate, confirmRestart } from "./update.js";
import { MAC, chord, keys, newCardClick } from "./keys.js";
import { applyTheme } from "./theme.js";

const terminals = () => leaves(L.root).filter((l) => l.card.kind === "terminal").map((l) => l.card);

// ---------- the Target ----------
/** The Terminal picked in a prompt bar, until another Terminal is used. */
let picked = null;
/** The Terminal Prompts go to: the one picked in a prompt bar, else the one used last. */
function target() {
  if (picked && nodeOfCard(picked)) return picked;
  picked = null;
  return lastUsed("terminal")?.card ?? null;
}

barHooks.target = target;
barHooks.terminals = terminals;
barHooks.terminalById = (id) => terminals().find((t) => t.id === id) ?? null;
barHooks.pick = (terminal) => { picked = terminal; refresh(); };
barHooks.show = (terminal) => { const n = nodeOfCard(terminal); if (n) touch(n.id); };
barHooks.newTerminal = (card, zone, prompt) => {
  const terminal = newTerminal({ prompt });
  addCard(terminal, { beside: nodeOfCard(card), zone });
  startTerminal(terminal);
};

// ---------- Cards ----------
/** Adds a Search on side `zone` of `card`: what's picked in it takes its place. */
function addSearch(card, zone) {
  hidePeek();
  const searching = new Search(zone);
  addCard(searching, { beside: nodeOfCard(card), zone });
  // At once, so what's typed right after picking a side lands in it.
  searching.focus();
}

/** Adds `card` as a new tab on the Card used last, shown at once (#5). */
function addTab(card) {
  const last = focused();
  return addCard(card, last ? { beside: last, zone: "center" } : {});
}

/** Does what an Action asks (ADR 0017): opens a Card of `plugin` with `input` as a new tab, or with
 *  `reuse`, gives `input` to the Card of `plugin` that's open, if one is. */
function useAction(plugin, input, reuse) {
  const shown = reuse && leaves(L.root).find((l) => l.card.kind === "plugin" && l.card.name === plugin && l.card.id != null);
  if (shown) {
    shown.card.act(input);
    touch(shown.id);
    return;
  }
  addTab(PluginCard.open(plugin, input));
}

/** Reads the Plugins' Actions again, as one may have been installed since, and draws the top bars again if they changed. */
async function loadActions() {
  try {
    if (!setActions(await pluginList())) return;
  } catch (e) {
    console.error("yap: can't list the Plugins:", e);
    return;
  }
  if (L.root) for (const { card } of leaves(L.root)) card.paintHead?.();
}

/** Shows `file` (`{ root, path }`): where a Viewer shows it already, else as a new tab. Returns its
 *  Viewer. */
function showFile(file) {
  const shown = leaves(L.root).find((l) => l.card.kind === "viewer" && l.card.file.root === file.root && l.card.file.path === file.path);
  if (shown) {
    touch(shown.id);
    return shown.card;
  }
  return addTab(new Viewer(file)).card;
}

/** A new Terminal, with what `createTerminal` takes in `opts`. Not started yet: `startTerminal` once it's on screen. */
const newTerminal = (opts = {}) => createTerminal(terminalHooks, (card) => hooks.headButtons(card), opts);

/** Starts `card`'s Session, and focuses it if `focus`. */
async function startTerminal(card, focus = true) {
  await card.start((e) => {
    notice(`Can't start a Terminal: ${e}`);
    closeCard(nodeOfCard(card));
  }, focus);
  // A Terminal's minimum depends on its font, so it's measured once one is drawn.
  const min = measured ? null : card.minimum();
  if (!min || !nodeOfCard(card)) return;
  measured = true;
  L.termMin = min;
  // Drawing again takes the focus from where it was.
  const had = document.activeElement;
  render();
  had?.focus();
}
/** Whether `L.termMin` was measured. */
let measured = false;

/** The Find Card, if it's open. */
const findCard = () => leaves(L.root).find((l) => l.card.kind === "find")?.card;

/** Shows the Find Card, there being one at most: `text` is looked for in it, if any. */
function showFind(text = "") {
  const card = findCard() ?? addTab(new FindCard()).card;
  touch(nodeOfCard(card).id);
  if (text) card.look(text);
  card.focus();
}

/** Shows the Settings Card, there being one at most: as a new tab on the Card used last, or brought
 *  forward if it's open already. */
function showSettings() {
  const shown = leaves(L.root).find((l) => l.card.kind === "settings");
  const card = shown?.card ?? addTab(new SettingsCard()).card;
  touch(nodeOfCard(card).id);
  card.focus();
}

/** Opens what was picked in ⌘P's search: `{ file }`, `{ view }` or `{ plugin }`, a Plugin's name. */
function openPicked(what) {
  if (what.file) showFile(what.file);
  else if (what.plugin) addTab(PluginCard.open(what.plugin));
  else if (what.view === "find") showFind();
  else { const card = newTerminal(); addTab(card); startTerminal(card); }
}

hooks.headButtons = (card) => [actionButtons(card, useAction), splitButton(card, addSearch)];
hooks.replaceWith = (node, what) => {
  if (what.file) { replaceCard(node, new Viewer(what.file)); return; }
  if (what.plugin) { replaceCard(node, PluginCard.open(what.plugin)); return; }
  if (what.view === "find") {
    if (findCard()) closeCard(node);
    else replaceCard(node, new FindCard());
    showFind();
    return;
  }
  const card = newTerminal();
  replaceCard(node, card);
  startTerminal(card);
};
L.newViewer = (file) => new Viewer(file);
L.lastCard = () => new Search();

const terminalHooks = {
  // Hovering a path peeks at it while no Viewer is open; with one, a click opens it there.
  hover: (file, event) => { if (!hasViewer()) peekSoon(file, event); },
  leave: () => peekLeave(),
  click: (file, event) => {
    if (newCardClick(event)) { hidePeek(); openFile(file, { newCard: true }); }
    else if (event.detail >= 2) { hidePeek(); openFile(file); }
    else if (hasViewer()) openFile(file);
    else showPeek(file, { x: event.clientX, y: event.clientY }, true);
  },
  dragStart: () => hidePeek(),
  // A Terminal whose Program exited closes.
  ended: (card) => { const n = nodeOfCard(card); if (n) closeCard(n); },
  close: (card) => closeCard(nodeOfCard(card)),
  renamed: () => refresh(),
  used: (card) => { if (picked && picked !== card) { picked = null; paintBars(); } },
  overview: (card, before) => {
    refresh();
    const { state, message } = card.overview;
    if (state !== before.state && (state === "done" || state === "blocked") && !visible(card)) {
      notified = { card, at: Date.now() };
      notify(`${card.label()} is ${state} · yap`, message || (state === "done" ? "Its turn ended" : "It needs you"));
    }
    markSeen();
  },
};

function hasViewer() {
  return document.querySelector("#tree .card.viewer") !== null;
}

// ---------- Agent state: seen, and notified ----------
/** Whether you can see `card`: the window has focus, and it isn't a hidden tab. */
function visible(card) {
  return document.hasFocus() && card.el.isConnected && getComputedStyle(card.el).visibility !== "hidden";
}

/** Tells the core about the Terminals you can see whose Agent is done: they turn idle (#7). */
function markSeen() {
  for (const t of terminals()) {
    if ((t.overview.state === "done" || t.overview.state === "error") && t.id != null && visible(t)) seenSession(t.id).catch(() => {});
  }
}

/** How long after a notification the window coming forward is taken as its click. */
const NOTIFIED_MS = 5 * 60 * 1000;

/** The Terminal of the last notification, and when. Notifications report no click, so the window
 *  coming forward soon after, while that Agent still waits for you, shows its Terminal. */
let notified = null;
/** Whether the window lost the focus only to a Plugin's page in it, which isn't the window coming forward. */
let toPlugin = false;
addEventListener("blur", () => { toPlugin = document.hasFocus() && !!document.activeElement?.classList.contains("pluginframe"); });
addEventListener("focus", () => {
  if (toPlugin) { toPlugin = false; return; }
  loadActions();
  const card = notified?.card;
  const waiting = card && ["done", "blocked"].includes(card.overview.state) && Date.now() - notified.at < NOTIFIED_MS;
  if (waiting && nodeOfCard(card) && !visible(card)) touch(nodeOfCard(card).id);
  notified = null;
  // After the Layout drew what focus showed.
  requestAnimationFrame(markSeen);
});

// ---------- the title bar ----------
/** How long the Layout waits to be saved after a change. */
const SAVE_DELAY = 300;
let saveTimer = null, savedLast = null;
/** Saves the Layout shortly, if it changed. */
function saveSoon() {
  saveTimer ??= setTimeout(() => {
    saveTimer = null;
    const layout = save(), text = JSON.stringify(layout);
    if (text === savedLast) return;
    savedLast = text;
    saveLayout(layout).catch((e) => console.error("yap: can't save the Layout:", e));
  }, SAVE_DELAY);
}

let shownTitle = null;
/** Keeps the title (the bar's, and the window's in the Dock and the window list) on the Workspace's
 *  name (a Workspace file's, else the folder's), the dot on the Terminal used last, and the prompt
 *  bars on the Target; and saves the Layout. */
L.onChange = () => {
  for (const { card } of leaves(L.root)) card.paintClose?.();
  paintBars();
  checkFind();
  saveSoon();
  // A tab picked in a Stack shows its Terminal: seen once it's drawn.
  requestAnimationFrame(markSeen);
  const last = lastUsed("terminal")?.card;
  document.getElementById("windot").replaceChildren(last ? stateDot(last.overview.state, stateTitle(last)) : "");
  const title = W.name || "yap";
  if (title === shownTitle) return;
  shownTitle = title;
  document.getElementById("wintitle").textContent = title;
  window.__TAURI__.window.getCurrentWindow().setTitle(title).catch(() => {});
};

/** Opens ⌘P's search over the Workspace. */
function openSearch() {
  hidePeek();
  closeFan(true);
  openPalette(openPicked);
}
document.querySelector("#titlebar .barsearch").innerHTML = search(15);
document.querySelector("#titlebar .barsearch").title = `Search files, the History, a Terminal, Plugins (${keys("⌘P")})`;
document.querySelector("#titlebar .barsearch").addEventListener("click", openSearch);

// ---------- what the CLI asks for ----------
async function showRemote(request) {
  if (request.kind === "notice") { notice(request.text); return; }
  if (request.kind === "update") { showUpdate(request); return; }
  if (request.kind === "confirm_restart") { confirmRestart(request.text); return; }
  // What the command that opened a Plugin's Card says, or that it has gone (and so the Card closes).
  if (request.kind === "plugin_message") { pluginCard(request.id)?.receive(request.message); return; }
  if (request.kind === "plugin_close") {
    const card = pluginCard(request.id);
    if (card && nodeOfCard(card)) { card.ended = true; closeCard(nodeOfCard(card)); }
    return;
  }
  if (request.kind === "close_card") { closeWhatsOpen(); return; }
  if (request.kind === "plugin_failed") { pluginCard(request.id)?.fail(request.why); return; }
  // A Plugin's Card is made before anything is awaited: its command may send it a message at once,
  // and a message for a Card that isn't there yet would be lost.
  if (request.kind === "plugin") {
    const card = addTab(PluginCard.fromRemote(request)).card;
    if (request.wait) addWait(card, request.wait);
    return;
  }
  // The Place may have joined just now: its Badge is shown right away.
  await refreshWorkspace().catch((e) => console.error("yap:", e));
  let card = null;
  if (request.kind === "file") card = showFile({ root: request.root, path: request.path });
  else if (request.kind === "terminal") {
    const terminal = newTerminal({ run: request.run });
    addTab(terminal);
    startTerminal(terminal);
  }
  if (card && request.wait) addWait(card, request.wait);
}

// ---------- start ----------
await refreshWorkspace().catch((e) => console.error("yap:", e));
/** Shows the Workspace and the Settings as they are now. */
function applyWorkspace() {
  const style = document.documentElement.style;
  style.setProperty("--mono", fontStack());
  style.setProperty("--zoom", W.zoom / 100);
  applyTheme();
  if (!L.root) return;
  const roots = new Set(W.places.map((p) => p.root));
  for (const { card } of leaves(L.root)) {
    card.workspaceChanged?.(roots);
    card.applyFont?.();
    card.applyTheme?.();
  }
  refresh();
}
applyWorkspace();
onWorkspace(applyWorkspace);
/** The Card that was saved as `saved`. */
function restoreCard(saved) {
  if (saved.kind === "viewer") return Viewer.restore(saved);
  // A History saved before it was a Plugin (ADR 0016).
  if (saved.kind === "history") return PluginCard.open("history", { root: saved.root, path: saved.path });
  if (saved.kind === "find") return new FindCard();
  if (saved.kind === "settings") return new SettingsCard();
  if (saved.kind === "search") return new Search("center", { focus: false });
  if (saved.kind === "plugin") return PluginCard.open(saved.name, saved.input);
  return newTerminal({ dir: saved.dir, conversation: saved.conversation });
}
// The Actions are known before the first Card draws its top bar.
await loadActions();
const ONE_TERMINAL = { type: "leaf", card: { kind: "terminal" }, used: 0 };
start((await savedLayout().catch((e) => console.error("yap:", e))) ?? ONE_TERMINAL, restoreCard);
render();
wireReferences();
listenRemote(showRemote);
const inUse = focused().card;
for (const card of terminals()) startTerminal(card, card === inUse);
if (inUse.kind === "search" || inUse.kind === "find") inUse.focus();

/** ⌘W (#33): closes an overlay if one is open, else the Card with Focus, as its ✕ does, else, with
 *  only the Search left that took the last Card's place, the window. */
function closeWhatsOpen() {
  if (paletteOpen()) closePalette();
  else if (fanOpen()) closeFan();
  else if (peekShown()) hidePeek();
  else if (onlySearchLeft()) closeWindow();
  else { const n = focused(); if (n) closeCard(n); }
}

/** The Card the cursor is in, else the one used last. */
const cardInUse = () => (leaves(L.root).find((l) => l.card.el.contains(document.activeElement)) ?? focused()).card;

// Keys the window takes before a Terminal sees them: ⌘ shortcuts (Ctrl+Shift on Linux, see keys.js),
// which a Terminal never gets, and, outside the Terminals, the keys of the Card used last.
addEventListener("keydown", (e) => {
  const inTerminal = e.target.closest?.(".termcard .frame");
  const typing = e.target.closest?.("input, textarea") && !inTerminal;
  const { cmd, shift, key } = chord(e);
  const take = () => { e.preventDefault(); e.stopPropagation(); };
  if (findKey(e)) { take(); return; }
  if (cmd && key === "f") {
    take();
    if (shift) { closePalette(); closeFan(true); hidePeek(); showFind(selectedText(cardInUse())); }
    else if (!paletteOpen()) { hidePeek(); openFind(cardInUse()); }
    return;
  }
  if (cmd && key === "p") { take(); openSearch(); return; }
  // ⌘1 to ⌘8 give Focus to the Card at that place in the Layout, ⌘9 to the last, as a browser's
  // tabs do: a Card on a hidden tab is shown.
  if (cmd && !shift && /^[1-9]$/.test(key)) {
    take();
    const all = leaves(L.root), n = key === "9" ? all.at(-1) : all[Number(key) - 1];
    if (n) { closePalette(); closeFan(true); hidePeek(); giveFocus(n); }
    return;
  }
  // ⌘L puts the cursor in the prompt bar of the Card with Focus, if it has one.
  if (cmd && !shift && key === "l") {
    take();
    const n = focused();
    if (n) { closePalette(); closeFan(true); hidePeek(); focusBar(n.card); }
    return;
  }
  if (cmd && ["+", "=", "-", "0"].includes(key)) {
    take();
    zoom(key === "0" ? 0 : key === "-" ? -1 : 1).then(refreshWorkspace).catch((err) => console.error("yap:", err));
    return;
  }
  // ⌘W and ⇧⌘W are in macOS's File menu, which hands ⌘W back as `close_card`; the page takes them
  // on Linux (#33).
  if (!MAC && cmd && key === "w") { take(); if (shift) closeWindow(); else closeWhatsOpen(); return; }
  if (cmd && key === ",") { take(); closePalette(); closeFan(true); hidePeek(); showSettings(); return; }
  if (cmd && key === "d") {
    take();
    const n = focused();
    if (n) { closePalette(); closeFan(true); addSearch(n.card, shift ? "bottom" : "right"); }
    return;
  }
  if (e.key === "Escape" && fanOpen()) { take(); closeFan(); return; }
  if (peekShown() && !typing && (e.key === " " || e.key === "Escape")) { take(); if (e.key === " ") expandPeek(); else hidePeek(); return; }
  if (inTerminal || typing || paletteOpen()) return;
  if (focused()?.card.onKey?.(e)) take();
}, true);

// Closing the search with Esc from anywhere, a Terminal included.
addEventListener("keydown", (e) => { if (e.key === "Escape" && paletteOpen()) closePalette(); }, true);
