// A Plugin's Card (ADR 0009, issue #14): the Card draws a hole, and the Plugin's page runs in a
// sandboxed iframe laid over it. The iframe lives in a layer of its own (`#plugins`), outside the
// Layout, because moving an iframe in the DOM reloads it and every change of the Layout moves Cards;
// CSS anchors keep each over its Card's hole. The page is built by the core (a policy that lets
// nothing out, and yap's script); this only loads it, and passes on what the interface says. What a
// Plugin sends is checked here as it comes: only its own iframe is heard, and only a few kinds of
// message.

import { h } from "./dom.js";
import { closeCard, nodeOfCard, refresh, touch, leaves, L } from "./layout.js";
import { hooks } from "./viewer.js";
import { iconOf, PLUGIN } from "./icons.js";
import { pluginSend, pluginRespond, pluginClose, pluginReady, openPluginCard } from "./backend.js";
import { W } from "./workspace.js";
import { chord } from "./keys.js";

/** Whether the page positions boxes by CSS anchors. Otherwise a script does (`placeAll`). */
const ANCHORS = CSS.supports("top: anchor(--a top)");

/** How far off screen a Plugin's frame goes while its Card isn't shown: far enough to be out of sight and of focus. */
const OFFSCREEN = "-9999px";

/** The longest title a Plugin may give its Card's tab, in characters, so a Plugin can't fill the tab bar. */
const MAX_TITLE = 200;

let nextAnchor = 0;

/** The Cards of Plugins, by the id the core names them with. */
const byId = new Map();

export class PluginCard {
  kind = "plugin";

  /** The Card of Plugin `name`, opened with `input`. `opened` is what the core made of it, `{ id,
   *  page, comes_back }`, or a promise of that: until it comes the Card says it's opening, and if
   *  it fails, why. */
  constructor(name, input, opened) {
    Object.assign(this, { id: null, name, input, comesBack: false, frame: null, shownTitle: null, ready: false, queue: [], ended: false, disposed: false });
    this.anchor = `--plugin-${nextAnchor++}`;
    this.head = h("div", { class: "toolbar head" }, h("span", { class: "grip" }, "⠿"), iconOf(PLUGIN), h("b", {}, name), h("div", { class: "spacer" }),
      ...hooks.headButtons(this),
      h("button", { class: "chip", title: "Close", onclick: () => this.close() }, "✕"));
    this.hole = h("div", { class: "grow hole", style: `anchor-name: ${this.anchor}` });
    this.note = h("div", { class: "pluginnote" }, "Opening…");
    this.el = h("div", { class: "card plugincard" }, this.head, this.hole, this.note);
    this.queue.push({ type: "open", input });
    Promise.resolve(opened).then((info) => this.load(info), (e) => this.fail(`Can't open the Plugin ${name}: ${e}`));
  }

  /** The Card the CLI asked for: `{ id, name, page, input, comes_back }`. */
  static fromRemote(request) { return new PluginCard(request.name, request.input, request); }

  /** A Card of Plugin `name` this window opens itself, from the Search or a saved Layout. */
  static open(name, input = null) { return new PluginCard(name, input, openPluginCard(name, input)); }

  /** The core made the Card: its page loads into a sandboxed iframe over the Card's hole. */
  load({ id, page, comes_back }) {
    Object.assign(this, { id, comesBack: !!comes_back });
    // Closed while it was opening: the core's Card goes too.
    if (this.disposed) { pluginClose(id).catch(() => {}); return; }
    this.note.remove();
    // Scripts only: no same-origin access, forms, popups, top navigation or downloads.
    this.frame = h("iframe", { class: "pluginframe", sandbox: "allow-scripts", title: this.name });
    if (ANCHORS) {
      this.frame.style.cssText = `top: anchor(${this.anchor} top, ${OFFSCREEN}); left: anchor(${this.anchor} left, ${OFFSCREEN}); width: anchor-size(${this.anchor} width, 0px); height: anchor-size(${this.anchor} height, 0px);`;
    }
    this.frame.srcdoc = page;
    document.getElementById("plugins").append(this.frame);
    byId.set(id, this);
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
  iconEl() { return iconOf(PLUGIN); }
  // Only a Card of a Plugin with a Backend comes back, opened with the same input (ADR 0013); the
  // others need the command that opened them.
  saved() { return this.comesBack ? { kind: "plugin", name: this.name, input: this.input } : null; }
  /** ⌘F: the Plugin shows its own find, if it has one. */
  findable() {
    this.frame?.focus();
    this.post({ type: "find" });
    return false;
  }
  focus() { this.frame?.focus(); }
  applyTheme() { this.sendTheme(); }

  dispose() {
    this.disposed = true;
    if (this.id !== null && !this.ended) pluginClose(this.id).catch((e) => console.error("yap:", e));
    this.ended = true;
    byId.delete(this.id);
    this.frame?.remove();
  }

  /** Sends the Plugin `message`, once its page has loaded. */
  post(message) {
    if (!this.ready) this.queue.push(message);
    else this.frame?.contentWindow?.postMessage({ yap: true, ...message }, "*");
  }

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
    }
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
