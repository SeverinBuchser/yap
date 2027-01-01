// A Plugin's Card (ADR 0009, issue #14): the Card draws a hole, and the Plugin's page runs in a
// sandboxed iframe laid over it. The iframe lives in a layer of its own (`#plugins`), outside the
// Layout, because moving an iframe in the DOM reloads it and every change of the Layout moves Cards;
// CSS anchors keep each over its Card's hole. The page is built by the core (a policy that lets
// nothing out, and yap's script); this only loads it, and passes on what the interface says. What a
// Plugin sends is checked here as it comes: only its own iframe is heard, and only a few kinds of
// message. A Plugin whose plugin.json asks for it has yap's prompt bar under its Card, which takes
// its References and, while a command waits, your Reply. A Plugin can put items in its Card's top
// bar, which yap draws with its own controls, and hears which you use (ADR 0016).

import { h, toast } from "./dom.js";
import { closeCard, nodeOfCard, refresh, touch, leaves, L } from "./layout.js";
import { hooks, lookAt } from "./viewer.js";
import { iconOf, viewSwitch, PLUGIN, HISTORY } from "./icons.js";
import { picker } from "./picker.js";
import { pluginAction, pluginSend, pluginRespond, pluginClose, pluginReady, pluginWorkspace, openPluginCard, resolveFile, noteProblem } from "./backend.js";
import { promptBar, addReference, waitBadge, endWaits } from "./promptbar.js";
import { W } from "./workspace.js";
import { chord } from "./keys.js";

/** Whether the page positions boxes by CSS anchors. Otherwise a script does (`placeAll`). */
const ANCHORS = CSS.supports("top: anchor(--a top)");

/** How far off screen a Plugin's frame goes while its Card isn't shown: far enough to be out of sight and of focus. */
const OFFSCREEN = "-9999px";

/** The longest title a Plugin may give its Card's tab, in characters, so a Plugin can't fill the tab bar. */
const MAX_TITLE = 200;

/** The longest a Reference's chip may be, in characters, and the longest of what else it says. */
const MAX_CHIP = 80;
const MAX_SAID = 2000;
/** The most JSON a Reference's `data` may be, as a message: the core checks it again (`Reply::new`). */
const MAX_DATA = 1_000_000;

/** The icon and name of yap's Built-in Plugins that have their own; the rest show the Plugin's icon and name. */
const BUILT_IN = { history: { icon: HISTORY, name: "History" } };

/** The most items a Plugin may put in its Card's top bar, and the most choices one may offer. */
const MAX_HEAD = 30;
const MAX_OPTIONS = 100;

/** `value` if it's a string, cut to `max` characters, else "". */
const text = (value, max = MAX_CHIP) => (typeof value === "string" ? value.slice(0, max) : "");

/** An item of `yap.setHead`, checked: only the kinds yap draws, with only text in them; null for anything else. */
function headItem(item) {
  if (!item || typeof item !== "object") return null;
  const { kind } = item, id = text(item.id), title = text(item.title, MAX_SAID);
  switch (kind) {
    case "nav": case "button": return { kind, id, title, label: text(item.label), disabled: item.disabled === true };
    case "note": return { kind, title, label: text(item.label) };
    case "filter": return { kind, id, title, label: text(item.label), clear: text(item.clear) };
    case "pick": case "switch": {
      const options = (Array.isArray(item.options) ? item.options : []).slice(0, MAX_OPTIONS)
        .filter((o) => typeof o?.value === "string")
        .map((o) => ({ value: o.value.slice(0, MAX_SAID), label: text(o.label) || text(o.value) }));
      return { kind, id, title, options, value: text(item.value, MAX_SAID) };
    }
    case "spacer": return { kind };
    default: return null;
  }
}

let nextAnchor = 0;

/** The Cards of Plugins, by the id the core names them with. */
const byId = new Map();

/** The ids of the Cards that closed: what their Backends still say as they end is dropped on purpose. */
const closed = new Set();

/** How often the page checks that each Plugin's page is over its Card, in ms: seldom enough to cost
 *  nothing, and often enough to see a blank Card before you've closed it. */
const PLACE_CHECK = 1000;

/** How long after it loads a page may be off its Card, in ms: longer than the animation a Card opens
 *  with, which scales the Card but not its page. */
const PLACE_SETTLES = 1000;

/** How far off its Card a page may be, in px, for rounding. */
const PLACE_SLACK = 2;

export class PluginCard {
  kind = "plugin";

  /** The Card of Plugin `name`, opened with `input`. `opened` is what the core made of it, `{ id,
   *  page, comes_back }`, or a promise of that: until it comes the Card says it's opening, and if
   *  it fails, why. */
  constructor(name, input, opened) {
    Object.assign(this, { id: null, name, input, comesBack: false, frame: null, shownTitle: null, ready: false, queue: [], ended: false, disposed: false, headItems: [], headShown: null, loadedAt: 0, misplacedNoted: false });
    this.anchor = `--plugin-${nextAnchor++}`;
    this.head = h("div", { class: "toolbar head" });
    this.paintHead();
    this.hole = h("div", { class: "grow hole", style: `anchor-name: ${this.anchor}` });
    this.note = h("div", { class: "pluginnote" }, "Opening…");
    this.el = h("div", { class: "card plugincard" }, this.head, this.hole, this.note);
    this.queue.push({ type: "open", input });
    Promise.resolve(opened).then((info) => this.load(info), (e) => this.fail(`Can't open the Plugin ${name}: ${e}`));
  }

  /** The Card the CLI asked for: `{ id, name, page, input, comes_back, waited }`, `waited` saying
   *  whether its command waits on it. */
  static fromRemote(request) {
    const card = new PluginCard(request.name, request.input, request);
    card.commandWaits = !!request.waited;
    return card;
  }

  /** Whether a command waits on it, or an Agent for your Reply in its bar: no new Card covers it
   *  (ADR 0018). */
  waited() {
    return (this.commandWaits && !this.ended) || !!this.waits?.length;
  }

  /** A Card of Plugin `name` this window opens itself, from the Search or a saved Layout. */
  static open(name, input = null) { return new PluginCard(name, input, openPluginCard(name, input)); }

  /** The core made the Card: its page loads into a sandboxed iframe over the Card's hole, with the
   *  prompt bar under it when the Plugin has one. */
  load({ id, page, comes_back, prompt_bar, settings }) {
    Object.assign(this, { id, comesBack: !!comes_back, hasBar: !!prompt_bar });
    // Closed while it was opening: the core's Card goes too.
    if (this.disposed) { pluginClose(id).catch(() => {}); return; }
    this.note.remove();
    if (this.hasBar) this.el.append(promptBar(this));
    // Scripts only: no same-origin access, forms, popups, top navigation or downloads.
    this.frame = h("iframe", { class: "pluginframe", sandbox: "allow-scripts", title: this.name });
    if (ANCHORS) {
      this.frame.style.cssText = `top: anchor(${this.anchor} top, ${OFFSCREEN}); left: anchor(${this.anchor} left, ${OFFSCREEN}); width: anchor-size(${this.anchor} width, 0px); height: anchor-size(${this.anchor} height, 0px);`;
    }
    // Before `open`, which is waiting already.
    if (settings) this.queue.unshift({ type: "settings", values: settings });
    this.frame.srcdoc = page;
    document.getElementById("plugins").append(this.frame);
    byId.set(id, this);
    this.loadedAt = performance.now();
  }

  /** The Card can't show its Plugin: it couldn't open, or its Backend failed. It says `why` (the
   *  end of the Backend's stderr) until you close it. */
  fail(why) {
    this.frame?.remove();
    this.frame = null;
    this.note.replaceChildren(h("pre", {}, why), h("button", { class: "chip", onclick: () => this.close() }, "Close"));
    this.note.classList.add("failed");
    this.el.append(this.note);
  }

  close() { const n = nodeOfCard(this); if (n) closeCard(n); }

  closable() { return true; }
  label() { return this.shownTitle || this.name; }
  title() { return `The ${this.name} Plugin`; }
  iconEl() { return iconOf(BUILT_IN[this.name]?.icon ?? PLUGIN); }

  /** The top bar: the Plugin's `nav` items in front of its icon and name (else the grip), its other
   *  items after them, then yap's buttons. A Plugin with no spacer of its own gets one before yap's. */
  paintHead() {
    const items = this.headItems;
    const lead = items.filter((i) => i.kind === "nav").map((i) => this.headEl(i));
    const rest = items.filter((i) => i.kind !== "nav").map((i) => this.headEl(i));
    this.head.replaceChildren(
      ...(lead.length ? lead : [h("span", { class: "grip" }, "⠿")]),
      iconOf(BUILT_IN[this.name]?.icon ?? PLUGIN), h("b", {}, BUILT_IN[this.name]?.name ?? this.name),
      ...rest, items.some((i) => i.kind === "spacer") ? "" : h("div", { class: "spacer" }),
      ...hooks.headButtons(this),
      h("button", { class: "chip", title: "Close", onclick: () => this.close() }, "✕"));
  }

  /** Item `i` of the top bar, drawn as yap's own Cards draw it; using it tells the Plugin `head(id, value)`. */
  headEl(i) {
    const used = (value = null) => this.post({ type: "head", id: i.id, value });
    const title = i.title || null;
    switch (i.kind) {
      case "nav": return h("button", { class: "nav", title, disabled: i.disabled, onclick: () => used() }, i.label);
      case "button": return h("button", { class: "chip", title, disabled: i.disabled, onclick: () => used() }, i.label);
      case "note": return h("span", { class: "crumbs note", title }, i.label);
      case "filter": return h("span", { class: "chip filter", title }, i.label, h("button", { title: i.clear || null, onclick: () => used() }, "✕"));
      case "switch": return viewSwitch(i.options.map((o) => [o.value, o.label]), i.value, (value) => used(value));
      case "pick": {
        const items = () => i.options.map((o) => ({ name: o.label, value: o.value }));
        return picker({ items, current: () => items().find((o) => o.value === i.value), onPick: (o) => used(o.value), title });
      }
      default: return h("div", { class: "spacer" });
    }
  }

  /** `yap.setHead(items)`: the Plugin's items for the top bar, drawn again only when they changed. */
  setHead(items) {
    if (!Array.isArray(items)) return;
    this.headItems = items.slice(0, MAX_HEAD).map(headItem).filter(Boolean);
    const shown = JSON.stringify(this.headItems);
    if (shown === this.headShown) return;
    this.headShown = shown;
    this.paintHead();
  }
  badges() { return waitBadge(this); }
  /** The window's Workspace changed: the Card's Backend hears it, from the core. */
  workspaceChanged() { if (this.id !== null && !this.disposed) pluginWorkspace(this.id).catch((e) => console.error("yap:", e)); }
  // Only a Card of a Plugin with a Backend comes back, opened with the same input (ADR 0013); the
  // others need the command that opened them.
  saved() { return this.comesBack ? { kind: "plugin", name: this.name, input: this.input } : null; }
  /** ⌘F: the Plugin shows its own find, if it has one. */
  findable() {
    this.frame?.focus();
    this.post({ type: "find" });
    return false;
  }
  /** Puts the cursor in the Plugin's page: focusing the frame alone leaves its page without the keys. */
  focus() {
    this.frame?.focus();
    if (this.ready) this.frame?.contentWindow?.postMessage({ yap: true, type: "focus" }, "*");
  }
  applyTheme() { this.sendTheme(); }

  dispose() {
    const where = performance.now() - this.loadedAt < PLACE_SETTLES ? null : misplaced(this);
    if (where) noteMisplaced(this, where);
    this.disposed = true;
    endWaits(this);
    if (this.id !== null && !this.ended) pluginClose(this.id).catch((e) => console.error("yap:", e));
    this.ended = true;
    byId.delete(this.id);
    if (this.id !== null) closed.add(this.id);
    this.frame?.remove();
  }

  /** Sends the Plugin `message`, once its page has loaded. */
  post(message) {
    if (!this.ready) this.queue.push(message);
    else this.frame?.contentWindow?.postMessage({ yap: true, ...message }, "*");
  }

  /** An Action that reuses this Card gave it `input` (ADR 0017): its Backend reads it, or without
   *  one the Frontend's `open` gets it, as if the Card were opened with it. */
  act(input) {
    if (this.comesBack) pluginAction(this.id, input).catch((e) => console.error("yap:", e));
    else this.post({ type: "open", input });
  }

  /** The Plugin's settings changed (ADR 0020). */
  settings(values) { this.post({ type: "settings", values }); }

  /** The command that opened the Card, or its Backend, sent `message`. */
  receive(message) { this.post({ type: "receive", message }); }

  /** The Theme's colours, as CSS variables on the Plugin page's root, and its `color-scheme`. */
  sendTheme() {
    if (this.ready) this.frame?.contentWindow?.postMessage({ yap: true, type: "theme", variables: W.theme.variables, scheme: W.theme.appearance }, "*");
  }

  /** The Plugin's page ran its script: it gets the Theme, then what was waiting for it, and its
   *  Backend, if it has one, starts. */
  start() {
    if (this.ready) return;
    this.ready = true;
    pluginReady(this.id).catch((e) => console.error("yap:", e));
    this.sendTheme();
    // The cursor goes into the Plugin only when its Card is the one in use, so `open` can focus a field.
    if (nodeOfCard(this) && L.mru[0] === nodeOfCard(this).id) {
      this.frame.focus();
      this.frame.contentWindow?.postMessage({ yap: true, type: "focus" }, "*");
    }
    for (const message of this.queue.splice(0)) this.post(message);
  }

  /** The Plugin said `message`: one of a few kinds, checked here. */
  heard(message) {
    switch (message.type) {
      case "ready": this.start(); break;
      case "title":
        if (typeof message.text !== "string") return;
        this.shownTitle = message.text.slice(0, MAX_TITLE);
        if (nodeOfCard(this)) refresh();
        break;
      case "send": pluginSend(this.id, message.message ?? null).catch(() => {}); break;
      case "respond":
        this.ended = true;
        pluginRespond(this.id, message.response ?? null).catch((e) => console.error("yap:", e));
        if (nodeOfCard(this)) closeCard(nodeOfCard(this));
        break;
      case "used": if (nodeOfCard(this)) touch(nodeOfCard(this).id); break;
      case "key": this.key(message); break;
      case "close": this.close(); break;
      case "head": this.setHead(message.items); break;
      case "openFile": this.openFile(message); break;
      case "reference": this.reference(message.reference); break;
    }
  }

  /** `yap.openFile({ root, path })`: a file of the Workspace, opened only to look at it, from this
   *  Card (ADR 0018). The core says whether it is one: a file outside the Workspace, or a root that
   *  isn't a Place, opens nothing. */
  async openFile({ root, path }) {
    if (typeof root !== "string" || typeof path !== "string" || !W.places.some((p) => p.root === root)) return;
    try {
      const file = await resolveFile(root, path);
      if (file.root && nodeOfCard(this)) lookAt(file, { opener: nodeOfCard(this) });
    } catch (e) {
      toast(String(e));
    }
  }

  /** `yap.reference({ chip, say, reply, file })`, in a Card with a prompt bar: adds a Reference to
   *  the next Prompt or Reply. `file`, a `{ root, path }` of the Workspace, is what it's about: its
   *  path as the Agent can open it takes the place of `{path}` in what a Prompt says, and is the
   *  Reply's `path`. `reply.data`, the Plugin's own JSON, goes into the Reply unread, with the
   *  Plugin's name. */
  reference(r) {
    if (!this.hasBar || typeof r?.chip !== "string" || typeof r.say !== "string") return;
    const reply = {};
    for (const key of ["commit", "path", "lines", "quote"]) if (typeof r.reply?.[key] === "string") reply[key] = r.reply[key].slice(0, MAX_SAID);
    const data = r.reply?.data;
    if (data != null) {
      // Too large for the core to pass on: no chip for something a Reply would leave out.
      if (JSON.stringify(data).length > MAX_DATA) return;
      Object.assign(reply, { plugin: this.name, data });
    }
    let file = null;
    if (r.file) {
      const { root, path } = r.file;
      const fine = typeof root === "string" && typeof path === "string" && W.places.some((p) => p.root === root) && !path.split("/").includes("..");
      if (!fine) return;
      file = { root, path };
    }
    const say = r.say.slice(0, MAX_SAID);
    addReference({
      chip: r.chip.slice(0, MAX_CHIP),
      file,
      say: (path) => (file ? say.replaceAll("{path}", path) : say),
      ref: (path) => (file ? { ...reply, path } : reply),
    });
  }

  /** A ⌘ shortcut pressed in the Plugin's page: yap takes it as if it were pressed in its own. Only
   *  ⌘ shortcuts pass; nothing else a Plugin says reaches yap as a key. */
  key(m) {
    if (typeof m.key !== "string" || typeof m.code !== "string") return;
    const event = new KeyboardEvent("keydown", { key: m.key, code: m.code, metaKey: !!m.metaKey, ctrlKey: !!m.ctrlKey, shiftKey: !!m.shiftKey, altKey: !!m.altKey, bubbles: true, cancelable: true });
    if (chord(event).cmd) this.frame.dispatchEvent(event);
  }
}

/** The Plugin's Card with core id `id`, if it's open. */
export const pluginCard = (id) => byId.get(id) ?? null;

/** Hands `message` to the Plugin's Card with core id `id`. One for a Card that was never here is
 *  logged: its Card would wait for it, blank, with nothing to say why (#46). */
export function pluginReceive(id, message) {
  const card = pluginCard(id);
  if (card) card.receive(message);
  else if (!closed.has(id)) noteProblem(`a message for the Plugin's Card ${id}, which this window doesn't have, was dropped`);
}

/** Where Card `card` and its page are, when the Card is shown and its page isn't over it; else null. */
function misplaced(card) {
  if (!card.frame || !card.hole.isConnected || getComputedStyle(card.el).visibility === "hidden") return null;
  const hole = card.hole.getBoundingClientRect(), frame = card.frame.getBoundingClientRect();
  const sides = ["left", "top", "width", "height"];
  if (!hole.width || !hole.height || sides.every((side) => Math.abs(hole[side] - frame[side]) <= PLACE_SLACK)) return null;
  const at = (r) => sides.map((side) => Math.round(r[side])).join(" ");
  return `the Card at ${at(hole)}, its page at ${at(frame)}`;
}

/** Logs that Card `card`'s page isn't over it: once, until it's right again. */
function noteMisplaced(card, where) {
  if (card.misplacedNoted) return;
  card.misplacedNoted = true;
  const anchor = getComputedStyle(card.hole).anchorName;
  noteProblem(`the page of the Plugin ${card.name} isn't over its Card ${card.id}: ${where} (left top width height), anchor ${anchor}, window ${innerWidth} ${innerHeight}, ready ${card.ready}`);
}

// A page that isn't over its Card leaves it blank. Nobody has caught yap at it yet (#46), so the page
// looks, now and then and as a Card closes (`dispose`), which is what you do with a blank one.
setInterval(() => {
  for (const card of byId.values()) {
    if (performance.now() - card.loadedAt < PLACE_SETTLES) continue;
    const where = misplaced(card);
    if (where) noteMisplaced(card, where);
    else card.misplacedNoted = false;
  }
}, PLACE_CHECK);

// Only the Plugin's own iframe is heard: other frames and windows aren't Plugins.
addEventListener("message", (e) => {
  if (!e.data?.yap) return;
  const card = [...byId.values()].find((c) => c.frame && c.frame.contentWindow === e.source);
  card?.heard(e.data);
});

// Without CSS anchors, a script keeps each iframe over its Card's hole.
if (!ANCHORS) {
  const place = () => {
    for (const card of byId.values()) {
      if (!card.frame) continue;
      const r = card.hole.getBoundingClientRect();
      const shown = card.hole.isConnected && getComputedStyle(card.el).visibility !== "hidden" && r.width > 0;
      Object.assign(card.frame.style, shown ? { top: `${r.top}px`, left: `${r.left}px`, width: `${r.width}px`, height: `${r.height}px` } : { top: OFFSCREEN, left: OFFSCREEN, width: "0", height: "0" });
    }
    requestAnimationFrame(place);
  };
  requestAnimationFrame(place);
}

/** Every Plugin's Card in the Layout. */
export const pluginCards = () => leaves(L.root).filter((l) => l.card.kind === "plugin").map((l) => l.card);
