// A Search: a Card holding a search field over a Workspace's files and the other Cards it can open
// (the History, Find, a new Terminal, and the Plugins' Cards). What you pick replaces it, in the same
// place. ⌘P's search shows the same results.

import { h, base, dir } from "./dom.js";
import { workspaceFiles, pluginList } from "./backend.js";
import { icon, kindOf } from "./render.js";
import { L, closeCard, nodeOfCard } from "./layout.js";
import { hooks } from "./viewer.js";
import { W, badgesOf, badgeEls, historyPlaces, refreshWorkspace } from "./workspace.js";
import { picker } from "./picker.js";
import { HISTORY, TERMINAL, PLUGIN, search, iconOf } from "./icons.js";

/** The History, a Built-in Plugin (ADR 0016), which the search offers among the views, by its name. */
const HISTORY_PLUGIN = "history";

/** What a search offers besides files: `{ view, name, icon, words, meta }`, or a Plugin's Card with
 *  `plugin` in place of `view`. */
const VIEWS = [
  { plugin: HISTORY_PLUGIN, name: "History", icon: HISTORY, words: "git history commits log changes", meta: "commits and uncommitted Changes", offered: () => historyPlaces().length > 0 },
  { view: "find", name: "Find", icon: search(), words: "find text grep", meta: "text in the Workspace's files" },
  { view: "terminal", name: "Terminal", icon: TERMINAL, words: "terminal shell zsh console session", meta: "a new shell, at the Workspace's root" },
];

/** What a search offers for each Plugin that can be opened (`pluginList()`): `{ plugin, name, icon,
 *  meta }`. Asked for again each time a search opens, so a Plugin installed meanwhile is there. */
export const pluginItems = (plugins) => plugins.filter((p) => p.name !== HISTORY_PLUGIN).map((p) => ({ plugin: p.name, name: p.name, icon: PLUGIN, meta: (p.builtin && BUILT_IN_META[p.name]) || "" }));

/** What the search says next to a Built-in Plugin; any other Plugin shows its name alone. */
const BUILT_IN_META = { docker: "containers: start, stop, a shell", issues: "GitHub and GitLab Issues" };

/** The Plugins that can be opened, as `pluginItems` makes them; none when they can't be listed. */
export const listPlugins = () => pluginList().then(pluginItems, (e) => { console.error("yap: can't list the Plugins:", e); return []; });

/** The most results a search lists. */
const MAX_RESULTS = 200;

/** Where a search looks: the whole Workspace. */
export const EVERYWHERE = { name: "Everywhere", roots: null };

/** A picker of where to search: `state.scope` is the choice, and `onPick()` runs with a new one. */
export function scopePicker(state, onPick, onClose) {
  return picker({
    items: () => (W.scopes.length > 1 ? [EVERYWHERE, ...W.scopes] : [EVERYWHERE]),
    current: () => state.scope,
    onPick: (scope) => { state.scope = scope; onPick(); },
    onClose,
    title: "Where to search (Tab)",
  });
}

/** What's left of `words` once those naming one of `badges` are taken out (`c`, or the `c/` of
 *  `c/file`), or null when none of them does. */
function withoutBadges(words, badges) {
  let named = false;
  const rest = [];
  for (const word of words) {
    const badge = badges.find((b) => word === b || word.startsWith(b + "/"));
    if (!badge) { rest.push(word); continue; }
    named = true;
    if (word.length > badge.length + 1) rest.push(word.slice(badge.length + 1));
  }
  return named ? rest : null;
}

/** The files of `files` that match `query`, in four groups: those of the Place it names, the
 *  changed ones of the main checkouts, the rest there, and those of Worktrees. */
function matching(files, query) {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const places = new Map();
  const place = (root) => {
    if (!places.has(root)) {
      const badges = badgesOf(root).map((b) => b.toLowerCase());
      // The root has no Badge: only `name/` names it, as its name alone is in most searches.
      const name = W.places.find((p) => p.root === root)?.name.toLowerCase();
      const own = badges.length || !words.some((w) => w.startsWith(name + "/")) ? badges : [name];
      places.set(root, { rest: withoutBadges(words, own), prefix: badges.map((b) => b + "/").join(""), worktree: W.places.find((p) => p.root === root)?.worktree });
    }
    return places.get(root);
  };
  const has = (text, parts) => parts.every((w) => text.includes(w));
  const named = [], others = [];
  for (const f of files) {
    if (f.change === "deleted") continue;
    const p = place(f.root), path = f.path.toLowerCase();
    if (p.rest && has(path, p.rest)) named.push(f);
    else if (has(p.prefix + path, words)) others.push(f);
  }
  let found = others;
  // Only when there are none at all, files with all its letters.
  if (!named.length && !others.length) found = files.filter((f) => f.change !== "deleted" && [...words.join("")].every((c) => f.path.toLowerCase().includes(c)));
  const changedFirst = (list) => [...list.filter((f) => f.change), ...list.filter((f) => !f.change)];
  const main = found.filter((f) => !place(f.root).worktree);
  return { named: changedFirst(named), changed: main.filter((f) => f.change), rest: main.filter((f) => !f.change), worktrees: changedFirst(found.filter((f) => place(f.root).worktree)) };
}

/**
 * The results of searching `files` (`[{ root, path, change }]`, or null while listing) in `scope`
 * for `query`: the views, the Plugins (`pluginItems`) among them, then the files. `sel` is the one
 * picked by the arrow keys; `go(item, event)` opens one. Returns `{ all, res }`: every result in
 * order, and their element.
 */
export function searchResults({ files, query, sel, go, scope = EVERYWHERE, error = null, plugins = [] }) {
  const q = query.toLowerCase();
  // A view matches when one of its words starts with what was typed.
  const views = VIEWS.filter((v) => (v.offered?.() ?? true) && (!q || v.words.split(" ").some((w) => w.startsWith(q))));
  // A Plugin matches when its name holds every word typed.
  const words = q.split(/\s+/).filter(Boolean);
  const pluginsFound = plugins.filter((p) => words.every((w) => p.name.toLowerCase().includes(w)));
  const { named, changed, rest, worktrees } = matching((files || []).filter((f) => !scope.roots || scope.roots.includes(f.root)), query);
  const all = [...views, ...pluginsFound, ...named, ...changed, ...rest, ...worktrees].slice(0, MAX_RESULTS);
  const at = new Map(all.map((item, i) => [item, i]));
  const row = (item) => {
    const i = at.get(item);
    if (i === undefined) return "";
    const on = i === sel ? " on" : "";
    if (item.view || item.plugin) return h("div", { class: "it" + on, onmousedown: (e) => { e.preventDefault(); go(item, e); } }, iconOf(item.icon), item.name, h("span", { class: "p" }, item.meta));
    return h("div", { class: "it" + on, onmousedown: (e) => { e.preventDefault(); go(item, e); } },
      icon(kindOf(item.path)), h("span", { class: "nm" }, base(item.path)), badgeEls(item.root), item.change ? h("span", { class: `stat st-${item.change[0].toUpperCase()}` }, item.change === "added" ? "new" : "changed") : "",
      h("span", { class: "p" }, dir(item.path)));
  };
  const section = (title, list) => (list.length ? [h("div", { class: "sec" }, title), list.slice(0, MAX_RESULTS).map(row)] : "");
  const res = h("div", { class: "res" },
    section("Views", [...views, ...pluginsFound]), section("There", named), section("Changed since the last commit", changed), section("Files", rest), section("Worktrees", worktrees),
    error ? h("div", { class: "none" }, error) : !files ? h("div", { class: "none" }, "Listing files…") : all.length ? "" : h("div", { class: "none" }, "Nothing matches"));
  return { all, res };
}

/** What opening `item`, a result of `searchResults`, asks for: `{ view }`, `{ plugin }` or `{ file }`. */
export const picked = (item) => (item.view ? { view: item.view } : item.plugin ? { plugin: item.plugin } : { file: { root: item.root, path: item.path } });

/** The magnifier in front of a search field. */
export const searchIcon = (size) => h("span", { class: "sico", html: search(size) });

export class Search {
  kind = "search";

  /** A Search over the Workspace. `zone` is the side it was added on ("right", "bottom" or
   *  "center"), which decides how it slides in. It takes the focus unless `focus` is false. */
  constructor(zone = "center", { focus = true } = {}) {
    this.zone = zone;
    this.q = "";
    this.sel = 0;
    this.scope = EVERYWHERE;
    this.files = null;
    this.plugins = [];
    this.error = null;
    this.input = h("input", { placeholder: "Search files, the History, a Terminal, Plugins…" });
    this.input.addEventListener("input", () => { this.q = this.input.value; this.sel = 0; this.paint(); });
    this.input.addEventListener("keydown", (e) => this.key(e));
    this.where = scopePicker(this, () => { this.sel = 0; this.paint(); }, () => this.input.focus());
    this.results = h("div", { class: "res" });
    this.head = h("div", { class: "toolbar head" }, h("span", { class: "grip" }, "⠿"), searchIcon(14), h("b", {}, "Search"), h("div", { class: "spacer" }),
      ...hooks.headButtons(this),
      this.close = h("button", { class: "chip", title: "Close (Esc)", onclick: () => closeCard(nodeOfCard(this)) }, "✕"));
    this.el = h("div", { class: "card search" }, this.head,
      h("div", { class: `searchview z-${zone}` }, h("label", { class: "qrow" }, searchIcon(17), this.input, this.where), this.results));
    this.paint();
    Promise.all([workspaceFiles(), refreshWorkspace()]).then(([files]) => (this.files = files), (e) => (this.error = String(e))).then(() => { this.where.paint(); this.paint(); });
    listPlugins().then((plugins) => { this.plugins = plugins; this.paint(); });
    // Once it's on screen, if whoever added it hasn't focused it already.
    if (focus) requestAnimationFrame(() => this.input.focus());
  }

  /** The only Card stays: something has to be open. */
  closable() { return L.root.card !== this; }
  /** Shows ✕ only while it can be closed. */
  paintClose() { this.close.hidden = !this.closable(); }
  saved() { return { kind: "search" }; }
  label() { return "Search"; }
  title() { return "Search"; }
  iconEl() { return searchIcon(12); }
  findable() { return false; }
  focus() { this.input.focus(); }

  paint() {
    const { all, res } = searchResults({ files: this.files, plugins: this.plugins, query: this.q, sel: this.sel, scope: this.scope, error: this.error, go: (item) => this.pick(item) });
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
    } else if (e.key === "Tab" && !e.shiftKey) {
      e.preventDefault();
      this.where.openMenu();
    } else if (e.key === "Enter" && this.all[this.sel]) {
      this.pick(this.all[this.sel]);
    } else if (e.key === "Escape") {
      e.stopPropagation();
      closeCard(nodeOfCard(this));
    }
  }

  /** Whether a split button put it on a side of a Card: a file picked in it is where you wanted it,
   *  so its Viewer isn't loose (ADR 0018). */
  onASide() {
    return this.zone === "right" || this.zone === "bottom";
  }

  /** Puts what was picked in this Card's place. */
  pick(item) {
    hooks.replaceWith(nodeOfCard(this), picked(item));
  }
}
