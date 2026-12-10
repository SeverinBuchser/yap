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
import { pluginSend, pluginRespond, pluginClose } from "./backend.js";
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

  /** The Card of Plugin `name`, with the core's `id`, loading `page` (what the core built) and
   *  opening it with `input`. */
  constructor({ id, name, page, input }) {
    Object.assign(this, { id, name, input, shownTitle: null, ready: false, queue: [], ended: false });
    this.anchor = `--plugin-${nextAnchor++}`;
    this.head = h("div", { class: "toolbar head" }, h("span", { class: "grip" }, "⠿"), iconOf(PLUGIN), h("b", {}, name), h("div", { class: "spacer" }),
      ...hooks.headButtons(this),
      h("button", { class: "chip", title: "Close", onclick: () => closeCard(nodeOfCard(this)) }, "✕"));
    this.hole = h("div", { class: "grow hole", style: `anchor-name: ${this.anchor}` });
    this.el = h("div", { class: "card plugincard" }, this.head, this.hole);
    // Scripts only: no same-origin access, forms, popups, top navigation or downloads.
    this.frame = h("iframe", { class: "pluginframe", sandbox: "allow-scripts", title: name });
    if (ANCHORS) {
      this.frame.style.cssText = `top: anchor(${this.anchor} top, ${OFFSCREEN}); left: anchor(${this.anchor} left, ${OFFSCREEN}); width: anchor-size(${this.anchor} width, 0px); height: anchor-size(${this.anchor} height, 0px);`;
    }
    this.frame.srcdoc = page;
    document.getElementById("plugins").append(this.frame);
    byId.set(id, this);
    this.queue.push({ type: "open", input });
  }

  closable() { return true; }
  label() { return this.shownTitle || this.name; }
  title() { return `The ${this.name} Plugin`; }
  iconEl() { return iconOf(PLUGIN); }
  // A Plugin's Card isn't saved: it comes back only if its command opens it again.
  saved() { return null; }
  /** ⌘F: the Plugin shows its own find, if it has one. */
  findable() {
    this.frame.focus();
    this.post({ type: "find" });
    return false;
  }
  focus() { this.frame.focus(); }
  applyTheme() { this.sendTheme(); }

  dispose() {
    if (!this.ended) pluginClose(this.id).catch((e) => console.error("yap:", e));
    this.ended = true;
    byId.delete(this.id);
    this.frame.remove();
  }

  /** Sends the Plugin `message`, once its page has loaded. */
  post(message) {
    if (!this.ready) this.queue.push(message);
    else this.frame.contentWindow?.postMessage({ yap: true, ...message }, "*");
  }

  /** The command that opened the Card sent `message`. */
  receive(message) { this.post({ type: "receive", message }); }

  /** The Theme's colours, as CSS variables on the Plugin page's root, and its `color-scheme`. */
  sendTheme() {
    if (this.ready) this.frame.contentWindow?.postMessage({ yap: true, type: "theme", variables: W.theme.variables, scheme: W.theme.appearance }, "*");
  }

  /** The Plugin's page ran its script: it gets the Theme, then what was waiting for it. */
  start() {
    this.ready = true;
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
  const card = [...byId.values()].find((c) => c.frame.contentWindow === e.source);
  card?.heard(e.data);
});

// Without CSS anchors, a script keeps each iframe over its Card's hole.
if (!ANCHORS) {
  const place = () => {
    for (const card of byId.values()) {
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
