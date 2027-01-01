// The window: a title bar with the search, and Cards in a Layout you arrange: Terminals, Viewers,
// Searches, the Find Card, the Settings Card and Plugins' Cards, the History's among them. It shows what the CLI asks for (ADR 0005), keeps the Target, and tells
// you when an Agent is done or blocked where you can't see it.

import { notice } from "./dom.js";
import { createTerminal, stateDot, stateTitle } from "./terminal.js";
import { L, start, save, render, refresh, focused, nodeOfCard, closeCard, onlySearchLeft, addCard, openCard, showCard, replaceCard, leaves, lastUsed, touch, giveFocus } from "./layout.js";
import { Viewer, openFile, lookAt, viewerOf, looseViewer, hooks } from "./viewer.js";
import { barHooks, paintBars, addWait, wireReferences, focusBar } from "./promptbar.js";
import { Search } from "./search.js";
import { FindCard } from "./findcard.js";
import { SettingsCard } from "./settings.js";
import { PluginCard, pluginCard, pluginReceive } from "./plugincard.js";
import { splitButton, closeFan, fanOpen } from "./splitmenu.js";
import { openPalette, closePalette, paletteOpen } from "./palette.js";
import { openFind, findKey, checkFind, selectedText } from "./find.js";
import { showPeek, peekSoon, peekLeave, hidePeek, expandPeek, peekShown } from "./peek.js";
import { listenRemote, seenSession, notify, zoom, savedLayout, saveLayout, closeWindow, pluginList } from "./backend.js";
import { W, fontStack, onWorkspace, refreshWorkspace } from "./workspace.js";
import { search } from "./icons.js";
import { actionButtons, setActions } from "./actions.js";
import { showUpdate, confirmRestart } from "./update.js";
import { keys, newCardClick, dispatchKey } from "./keys.js";
import { commandHooks } from "./commands.js";
import { reloadEnvironment, reloadChanged, reloadClosed } from "./reload.js";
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

/** Does what an Action on `card` asks (ADR 0017): opens a Card of `plugin` with `input` at its Home,
 *  never over `card` (ADR 0018), or with `reuse`, gives `input` to the Card of `plugin` that's open,
 *  if one is. */
function useAction(card, plugin, input, reuse) {
  const shown = reuse && leaves(L.root).find((l) => l.card.kind === "plugin" && l.card.name === plugin && l.card.id != null);
  if (shown) {
    shown.card.act(input);
    touch(shown.id);
    return;
  }
  openCard(PluginCard.open(plugin, input), { opener: nodeOfCard(card) });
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

/** Shows `file` (`{ root, path }`) as a command asked, from node `opener`: where a Viewer shows it
 *  already, else in a new Viewer at the Home (ADR 0018). It takes Focus with `focus`, else it's only
 *  shown. Returns its Viewer. */
function showFile(file, { opener = null, focus = true } = {}) {
  const shown = viewerOf(file);
  if (!shown) return openFile(file, { opener, focus }).card;
  // A command shows it on purpose: the Loose Viewer showing it is kept.
  shown.card.keep();
  if (focus) touch(shown.id);
  else showCard(shown);
  return shown.card;
}

/** The node of the Card a request from the core was opened from (`{ terminal }` or `{ plugin }`),
 *  if it's still open. */
function openerOf(opener) {
  const card = opener?.terminal != null ? terminals().find((t) => t.id === opener.terminal)
    : opener?.plugin != null ? pluginCard(opener.plugin) : null;
  return (card && nodeOfCard(card)) ?? null;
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
  const card = findCard() ?? openCard(new FindCard()).card;
  touch(nodeOfCard(card).id);
  if (text) card.look(text);
  card.focus();
}

/** Shows the Settings Card, there being one at most: at its Home, or brought forward if it's open
 *  already. */
function showSettings() {
  const shown = leaves(L.root).find((l) => l.card.kind === "settings");
  const card = shown?.card ?? openCard(new SettingsCard()).card;
  touch(nodeOfCard(card).id);
  card.focus();
}

/** Opens what was picked in ⌘P's search, at its Home: `{ file }`, only to look at it, `{ view }` or
 *  `{ plugin }`, a Plugin's name. */
function openPicked(what) {
  if (what.file) lookAt(what.file);
  else if (what.plugin) openCard(PluginCard.open(what.plugin));
  else if (what.view === "find") showFind();
  else { const card = newTerminal(); openCard(card); startTerminal(card); }
}

hooks.headButtons = (card) => [actionButtons(card, (...asked) => useAction(card, ...asked)), splitButton(card, addSearch)];
hooks.replaceWith = (node, what) => {
  // A file picked in a Search a split button put on a side is where you wanted it: it isn't loose
  // (ADR 0018).
  if (what.file && node.card.onASide()) { replaceCard(node, new Viewer(what.file)); return; }
  if (what.file) { replaceLoose(node, what.file); return; }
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

/** Puts the Loose Viewer of `file` in node `node`'s place, a Search picking it (ADR 0018): the Loose
 *  Viewer there was closes. */
function replaceLoose(node, file) {
  const old = looseViewer();
  replaceCard(node, new Viewer(file, [file], { loose: true }));
  if (old) closeCard(old);
}
L.lastCard = () => new Search();

const terminalHooks = {
  // Hovering a path peeks at it while no Viewer is open; with one, a click opens it only to look
  // (ADR 0018). ⌘-click opens a Viewer that isn't loose. What opens never covers the Terminal.
  hover: (file, event, terminal) => { if (!hasViewer()) peekSoon(file, event, terminal); },
  leave: () => peekLeave(),
  click: (file, event, terminal) => {
    const opener = nodeOfCard(terminal);
    if (newCardClick(event)) { hidePeek(); openFile(file, { opener }); }
    else if (event.detail >= 2 || hasViewer()) { hidePeek(); lookAt(file, { opener }); }
    else showPeek(file, { x: event.clientX, y: event.clientY }, true, terminal);
  },
  dragStart: () => hidePeek(),
  // A Terminal whose Program exited closes.
  ended: (card) => { reloadClosed(card.id); const n = nodeOfCard(card); if (n) closeCard(n); },
  close: (card) => closeCard(nodeOfCard(card)),
  renamed: () => refresh(),
  used: (card) => { if (picked && picked !== card) { picked = null; paintBars(); } },
  overview: (card, before) => {
    refresh();
    reloadChanged(card);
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

// A drag that starts in the page stays the page's over a frame (style.css): text marked in a Terminal
// up to a Plugin's Card would else never be let go, and Claude Code copies it only then.
const pressed = (on) => document.body.classList.toggle("pressed", on);
addEventListener("mousedown", () => {
  pressed(true);
  // The click that brings the window forward may come before its `focus`: the Card clicked wins.
  notified = null;
}, true);
addEventListener("mouseup", (e) => pressed(e.buttons !== 0), true);
// A release the page didn't hear, such as one a system menu took.
addEventListener("mousemove", (e) => { if (!e.buttons) pressed(false); }, true);
addEventListener("blur", () => pressed(false));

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

/** Opens ⌘P's search over the Workspace, or with `commands`, over the Commands that apply to the
 *  Card with Focus (ADR 0019). */
function openSearch(commands = false) {
  hidePeek();
  closeFan(true);
  openPalette(openPicked, { commands, card: focused()?.card ?? null });
}
document.querySelector("#titlebar .barsearch").innerHTML = search(15);
document.querySelector("#titlebar .barsearch").title = `Search files, the History, a Terminal, Plugins (${keys("⌘P")})`;
document.querySelector("#titlebar .barsearch").addEventListener("click", () => openSearch());

// ---------- what the CLI asks for ----------
async function showRemote(request) {
  if (request.kind === "notice") { notice(request.text); return; }
  if (request.kind === "update") { showUpdate(request); return; }
  if (request.kind === "confirm_restart") { confirmRestart(request.text); return; }
  // What the command that opened a Plugin's Card says, or that it has gone (and so the Card closes).
  if (request.kind === "plugin_message") { pluginReceive(request.id, request.message); return; }
  if (request.kind === "plugin_settings") { pluginCard(request.id)?.settings(request.values); return; }
  if (request.kind === "plugin_close") {
    const card = pluginCard(request.id);
    if (card && nodeOfCard(card)) { card.ended = true; closeCard(nodeOfCard(card)); }
    return;
  }
  if (request.kind === "close_card") { closeWhatsOpen(); return; }
  if (request.kind === "plugin_failed") { pluginCard(request.id)?.fail(request.why); return; }
  // A Plugin's Card is made before anything is awaited: its command may send it a message at once,
  // and a message for a Card that isn't there yet would be lost.
  // A Card a command opens takes Focus only when the command waits on it (ADR 0018).
  if (request.kind === "plugin") {
    const card = PluginCard.fromRemote(request);
    // Before it's placed: a Card waited on is one no other Card covers.
    if (request.wait) addWait(card, request.wait);
    openCard(card, { opener: openerOf(request.opener), focus: request.waited });
    return;
  }
  // The Place may have joined just now: its Badge is shown right away.
  await refreshWorkspace().catch((e) => console.error("yap:", e));
  const opener = openerOf(request.opener);
  if (request.kind === "file") {
    const card = showFile({ root: request.root, path: request.path }, { opener, focus: !!request.wait || request.yours });
    if (request.wait) addWait(card, request.wait);
  } else if (request.kind === "terminal") {
    const terminal = newTerminal({ run: request.run, hears: request.hears });
    openCard(terminal, { opener, focus: false });
    startTerminal(terminal, false);
  }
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

/** Closes what's over the Cards: ⌘P's search, the split fan and the peek. */
function closeOverlays() {
  closePalette();
  closeFan(true);
  hidePeek();
}

// What the Commands do (ADR 0019); commands.js holds their names and keys.
Object.assign(commandHooks, {
  search: () => openSearch(),
  commands: () => openSearch(true),
  reloadEnvironment: () => reloadEnvironment((id) => terminals().find((t) => t.id === id)),
  find: () => { if (!paletteOpen()) { hidePeek(); openFind(cardInUse()); } },
  findInWorkspace: () => { closeOverlays(); showFind(selectedText(cardInUse())); },
  splitRight: () => split("right"),
  splitDown: () => split("bottom"),
  // ⌘1 to ⌘8 give Focus to the Card at that place in the Layout, ⌘9 (`null`) to the last, as a
  // browser's tabs do: a Card on a hidden tab is shown.
  focusCard: (place) => {
    const all = leaves(L.root), n = place === null ? all.at(-1) : all[place - 1];
    if (n) { closeOverlays(); giveFocus(n); }
  },
  // ⌘L puts the cursor in the prompt bar of the Card with Focus, if it has one.
  promptBar: () => { const n = focused(); if (n) { closeOverlays(); focusBar(n.card); } },
  zoom: (steps) => zoom(steps).then(refreshWorkspace).catch((err) => console.error("yap:", err)),
  settings: () => { closeOverlays(); showSettings(); },
  // ⌘W and ⇧⌘W are in macOS's File menu, which hands ⌘W back as `close_card` (#33).
  closeCard: () => closeWhatsOpen(),
  closeWindow: () => closeWindow(),
});

/** Adds a Search on side `zone` of the Card with Focus. */
function split(zone) {
  const n = focused();
  if (n) { closePalette(); closeFan(true); addSearch(n.card, zone); }
}

// Keys the window takes before a Terminal sees them: the Commands' (⌘ shortcuts, Ctrl+Shift on
// Linux, see keys.js), which a Terminal never gets, and, outside the Terminals, the keys of the
// Card used last.
addEventListener("keydown", (e) => {
  const inTerminal = e.target.closest?.(".termcard .frame");
  const typing = e.target.closest?.("input, textarea") && !inTerminal;
  const take = () => { e.preventDefault(); e.stopPropagation(); };
  if (dispatchKey(e, focused()?.card ?? null)) { take(); return; }
  if (findKey(e)) { take(); return; }
  if (e.key === "Escape" && fanOpen()) { take(); closeFan(); return; }
  if (peekShown() && !typing && (e.key === " " || e.key === "Escape")) { take(); if (e.key === " ") expandPeek(); else hidePeek(); return; }
  if (inTerminal || typing || paletteOpen()) return;
  if (focused()?.card.onKey?.(e)) take();
}, true);

// Closing the search with Esc from anywhere, a Terminal included.
addEventListener("keydown", (e) => { if (e.key === "Escape" && paletteOpen()) closePalette(); }, true);
