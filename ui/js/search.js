// A Search: a Card holding a search field over a Project's files and the other Cards it can open
// (the History, a new Terminal). What you pick replaces it, in the same place. ⌘P's search shows
// the same results.

import { h, base, dir } from "./dom.js";
import { projectFiles } from "./backend.js";
import { icon, kindOf } from "./render.js";
import { closeCard, nodeOfCard } from "./layout.js";
import { hooks } from "./viewer.js";
import { HISTORY, TERMINAL, search, iconOf } from "./icons.js";

/** What a search offers besides files: `{ view, name, icon, words, meta }`. */
const VIEWS = [
  { view: "history", name: "History", icon: HISTORY, words: "git history commits log changes", meta: "commits and uncommitted Changes" },
  { view: "terminal", name: "Terminal", icon: TERMINAL, words: "terminal shell zsh console session", meta: "a new shell, in this folder" },
];

/**
 * The results of searching `files` (`[{ path, change }]`, or null while listing) for `query`: the
 * views first, then the changed files, then the rest. `sel` is the one picked by the arrow keys;
 * `go(item, event)` opens one. Returns `{ all, res }`: every result in order, and their element.
 */
export function searchResults({ files, query, sel, go, error = null }) {
  const q = query.toLowerCase();
  // A view matches when one of its words starts with what was typed.
  const views = VIEWS.filter((v) => !q || v.words.split(" ").some((w) => w.startsWith(q)));
  // Files whose path contains what was typed; only when there are none, files with all its letters.
  const list = files || [];
  const exact = list.filter((f) => f.path.toLowerCase().includes(q));
  const found = exact.length ? exact : list.filter((f) => [...q].every((c) => f.path.toLowerCase().includes(c)));
  const changed = found.filter((f) => f.change && f.change !== "deleted"), rest = found.filter((f) => !f.change);
  const all = [...views, ...changed, ...rest].slice(0, 200);
  const row = (item) => {
    const i = all.indexOf(item);
    if (i < 0) return "";
    const on = i === sel ? " on" : "";
    if (item.view) return h("div", { class: "it" + on, onmousedown: (e) => { e.preventDefault(); go(item, e); } }, iconOf(item.icon), item.name, h("span", { class: "p" }, item.meta));
    return h("div", { class: "it" + on, onmousedown: (e) => { e.preventDefault(); go(item, e); } },
      icon(kindOf(item.path)), h("span", { class: "nm" }, base(item.path)), item.change ? h("span", { class: `stat st-${item.change[0].toUpperCase()}` }, item.change === "added" ? "new" : "changed") : "",
      h("span", { class: "p" }, dir(item.path)));
  };
  const res = h("div", { class: "res" },
    views.length ? h("div", { class: "sec" }, "Views") : "", views.map(row),
    changed.length ? h("div", { class: "sec" }, "Changed since the last commit") : "", changed.map(row),
    rest.length ? h("div", { class: "sec" }, "Files") : "", rest.map(row),
    error ? h("div", { class: "none" }, error) : !files ? h("div", { class: "none" }, "Listing files…") : all.length ? "" : h("div", { class: "none" }, "Nothing matches"));
  return { all, res };
}

/** The magnifier in front of a search field. */
export const searchIcon = (size) => h("span", { class: "sico", html: search(size) });

export class Search {
  kind = "search";

  /** A Search over the Project at `root` (a promise of its path). `zone` is the side it was added
   *  on ("right", "bottom" or "center"), which decides how it slides in. */
  constructor(root, zone = "center") {
    this.rootP = root;
    this.q = "";
    this.sel = 0;
    this.files = null;
    this.error = null;
    this.input = h("input", { placeholder: "Search files, the History, a Terminal…" });
    this.input.addEventListener("input", () => { this.q = this.input.value; this.sel = 0; this.paint(); });
    this.input.addEventListener("keydown", (e) => this.key(e));
    this.results = h("div", { class: "res" });
    this.head = h("div", { class: "toolbar head" }, h("span", { class: "grip" }, "⠿"), searchIcon(14), h("b", {}, "Search"), h("div", { class: "spacer" }),
      ...hooks.headButtons(this),
      h("button", { class: "chip", title: "Close (Esc)", onclick: () => closeCard(nodeOfCard(this)) }, "✕"));
    this.el = h("div", { class: "card search" }, this.head,
      h("div", { class: `searchview z-${zone}` }, h("label", { class: "qrow" }, searchIcon(17), this.input), this.results));
    this.paint();
    root.then((r) => projectFiles(r)).then((files) => (this.files = files), (e) => (this.error = String(e))).then(() => this.paint());
    // Once it's on screen, if whoever added it hasn't focused it already.
    requestAnimationFrame(() => this.input.focus());
  }

  closable() { return true; }
  label() { return "Search"; }
  title() { return "Search"; }
  iconEl() { return searchIcon(12); }
  root() { return this.rootP; }
  focus() { this.input.focus(); }

  paint() {
    const { all, res } = searchResults({ files: this.files, query: this.q, sel: this.sel, error: this.error, go: (item) => this.pick(item) });
    this.all = all;
    this.results.replaceWith(res);
    this.results = res;
    res.querySelector(".it.on")?.scrollIntoView({ block: "nearest" });
  }

  key(e) {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      this.sel = (this.sel + (e.key === "ArrowDown" ? 1 : -1) + this.all.length) % Math.max(1, this.all.length);
      this.paint();
    } else if (e.key === "Enter" && this.all[this.sel]) {
      this.pick(this.all[this.sel]);
    } else if (e.key === "Escape") {
      e.stopPropagation();
      closeCard(nodeOfCard(this));
    }
  }

  /** Puts what was picked in this Card's place. */
  async pick(item) {
    const root = await this.rootP;
    hooks.replaceWith(nodeOfCard(this), item.view ? { view: item.view, root } : { file: { root, path: item.path } });
  }
}
