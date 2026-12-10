// The Layout: Cards in Splits and Stacks. The Layout you arranged is never changed by resizing:
// each Split is a CSS size container, and a rule written per Split (in <style id="folds">) folds it
// into a Stack while its Cards don't fit. Resizing the window runs no script.
//
// A node is { id, type: "leaf", card } or { id, type: "row" | "col" | "stack", kids, sizes }.
// A card is a Terminal, a Viewer, the History, a Search, the Find Card, the Settings Card or a Plugin's:
// { kind, el, closable(), label(), iconEl(), title(), saved(), badges?(), dispose?() }, kind being "terminal",
// "viewer", "history", "search", "find", "settings" or "plugin"; `badges()` gives what its tab shows after the name (an Agent's
// dot, a mark while an Agent waits on it), and `saved()` what's saved of it, or null when it doesn't come back.

import { h } from "./dom.js";
import { protoDropAt, protoDragEnd, protoHalves } from "./prototype-drop.js"; // PROTOTYPE (#29)

/** The gap between Cards, in px, as in style.css (`--gap`). */
export const GAP = 8;
/** Height of a Stack's tab strip, margin included, as in style.css (`.node > .tabs`). */
const TAB_H = 36;
/** Size a Viewer needs to be readable: a toolbar, a few lines, and room for its controls. */
export const VIEWER_MIN = { w: 420, h: 280 };
/** How close to the window's edge a drop puts a Card beside everything. */
const EDGE_ZONE = 26;

let nextId = 0;
const leaf = (card) => ({ id: "c" + ++nextId, type: "leaf", card });
const split = (type, kids, sizes) => ({ id: "n" + ++nextId, type, kids, sizes: sizes || kids.map(() => 1) });

/** The Layout, and the Cards from most to least recently used. `lastCard()` makes the Card that
 *  takes the place of the last one when it closes. */
export const L = { root: null, mru: [], termMin: { w: 520, h: 280 }, onChange: () => {}, newViewer: null, lastCard: null };

/** Starts the Layout as `saved` (see `save`) had it, `make(card)` making each Card from what was
 *  saved of it. */
export function start(saved, make) {
  const used = new Map();
  const build = (s) => {
    if (s.type !== "leaf") return split(s.type, s.kids.map(build), [...s.sizes]);
    const n = leaf(make(s.card));
    used.set(n.id, s.used);
    attach(n);
    return n;
  };
  L.root = normalize(build(saved));
  L.mru = [...used.keys()].sort((a, b) => used.get(a) - used.get(b));
}

/** The Layout as it's saved: `{ type: "leaf", card, used }`, `used` counting the Cards used more
 *  recently, or `{ type, kids, sizes }`. A Card that isn't saved (`saved()` gives null: a Plugin's)
 *  is left out; a Layout of nothing else is saved as a Search. */
export function save() {
  return saved(L.root) ?? { type: "leaf", card: { kind: "search" }, used: 0 };
}
function saved(n) {
  if (n.type === "leaf") {
    const card = n.card.saved();
    return card && { type: "leaf", card, used: Math.max(0, L.mru.indexOf(n.id)) };
  }
  const kids = [], sizes = [];
  n.kids.forEach((k, i) => {
    const s = saved(k);
    if (s) { kids.push(s); sizes.push(n.sizes[i]); }
  });
  if (kids.length < 2) return kids[0] ?? null;
  return { type: n.type, kids, sizes };
}

export const leaves = (n) => (n.type === "leaf" ? [n] : n.kids.flatMap(leaves));
export function find(id, n = L.root) {
  if (n.id === id) return n;
  if (n.type === "leaf") return null;
  for (const k of n.kids) { const f = find(id, k); if (f) return f; }
  return null;
}
export function parentOf(id, n = L.root) {
  if (n.type === "leaf") return null;
  for (const k of n.kids) { if (k.id === id) return n; const p = parentOf(id, k); if (p) return p; }
  return null;
}
function replaceNode(old, neu) {
  const p = parentOf(old.id);
  if (!p) L.root = neu;
  else p.kids[p.kids.indexOf(old)] = neu;
}
export const nodeOfCard = (card) => leaves(L.root).find((l) => l.card === card);
/** The Card used last. */
export const focused = () => find(L.mru[0]);
/** The Card of `kind` used last, if any. */
export const lastUsed = (kind) => L.mru.map((id) => find(id)).find((n) => n && n.card.kind === kind);
/** The Viewer used last, if any. */
export const focusedViewer = () => lastUsed("viewer");
/** What a Stack shows: the Card inside it you used last. */
const activeOf = (n) => { const ids = leaves(n).map((l) => l.id); return L.mru.find((id) => ids.includes(id)) || ids[0]; };

// Tidy up after a change: a Split with one Card is just that Card, and a Stack in a Stack joins it.
// A row in a row stays a level of its own, so every Split you make folds on its own.
function normalize(n) {
  if (n.type === "leaf") return n;
  const kids = [], sizes = [];
  n.kids.map(normalize).forEach((k, i) => {
    if (k.type === "stack" && n.type === "stack") {
      const total = k.sizes.reduce((a, b) => a + b, 0);
      k.kids.forEach((kk, j) => { kids.push(kk); sizes.push((k.sizes[j] / total) * n.sizes[i]); });
    } else { kids.push(k); sizes.push(n.sizes[i]); }
  });
  n.kids = kids;
  n.sizes = sizes;
  return kids.length === 1 ? kids[0] : n;
}
function remove(n) {
  const p = parentOf(n.id);
  if (!p) return;
  const i = p.kids.indexOf(n);
  p.kids.splice(i, 1);
  p.sizes.splice(i, 1);
  L.root = normalize(L.root);
}
/** Puts `m` beside `target` ("left", "right", "top", "bottom"), always as a new Split in its place,
 *  or in a Stack with it ("center"). */
function place(m, target, zone) {
  if (zone === "center") {
    if (target.type === "stack") { target.kids.push(m); target.sizes.push(1); }
    else replaceNode(target, split("stack", [target, m]));
  } else {
    const type = zone === "left" || zone === "right" ? "row" : "col", after = zone === "right" || zone === "bottom";
    replaceNode(target, split(type, after ? [target, m] : [m, target]));
  }
  L.root = normalize(L.root);
  if (!protoHalves()) makeRoom(m); // PROTOTYPE (#29): with halves, a drop takes half its target, nothing else moves
}
/** Gives the branch `m` joined a bigger share in each Split around it, one Card's worth, so room
 *  is shared by how many Cards each side holds and a new Split doesn't fold while the window has
 *  room for it. Shares you set by dragging keep their proportions otherwise. */
function makeRoom(m) {
  for (let k = m, p = parentOf(m.id); p; k = p, p = parentOf(p.id)) {
    if (p.type === "stack" || k === m) continue;
    const n = leaves(k).length, i = p.kids.indexOf(k);
    if (n > 1) p.sizes[i] *= n / (n - 1);
  }
}
/** Where a Card next to `n` goes: beside the whole Stack when `n` is in one. */
const besideTarget = (n) => { const p = parentOf(n.id); return p && p.type === "stack" ? p : n; };

/** Marks the Card of `id` used, and shows it if it's in a Stack. */
export function touch(id) {
  if (L.mru[0] === id) return;
  L.mru = [id, ...L.mru.filter((x) => x !== id)];
  refresh();
}

/** Adds `card` as a new Card: on side `zone` of `beside` (a node), or, without one, beside the
 *  Viewer used last on the first side where it fits without folding anything, else in its
 *  Stack. */
export function addCard(card, { beside = null, zone = null } = {}) {
  const n = leaf(card);
  attach(n);
  if (beside) place(n, besideTarget(beside), zone);
  else {
    const anchor = focusedViewer() || find(L.mru[0]) || L.root;
    const target = besideTarget(anchor);
    const r = anchor.card.el.getBoundingClientRect(), tall = r.height > r.width;
    const sides = tall ? ["bottom", "right", "top", "left"] : ["right", "bottom", "left", "top"];
    place(n, target, sides.find((z) => wouldFit(null, target, z, card.kind)) || "center");
  }
  L.mru = [n.id, ...L.mru];
  card.el.classList.add("born");
  card.el.addEventListener("animationend", () => card.el.classList.remove("born"), { once: true });
  render();
  return n;
}

/** Puts `card` in the place of node `n`'s Card, which goes away: a Search turning into what was
 *  picked in it. */
export function replaceCard(n, card) {
  n.card.dispose?.();
  n.card = card;
  attach(n);
  L.mru = [n.id, ...L.mru.filter((x) => x !== n.id)];
  card.el.classList.add("filled");
  card.el.addEventListener("animationend", () => card.el.classList.remove("filled"), { once: true });
  render();
}

/** Closes the Card of node `n`, unless it can't be closed. A Search takes the place of the last
 *  one. */
export function closeCard(n) {
  if (!n.card.closable()) return;
  if (n === L.root) {
    n.card.el.remove();
    replaceCard(n, L.lastCard());
    n.card.focus?.();
    return;
  }
  remove(n);
  L.mru = L.mru.filter((x) => x !== n.id);
  n.card.dispose?.();
  n.card.el.remove();
  render();
}

// ---------- sizes: what fits where ----------
const leafMin = (n) => (n.card.kind === "terminal" ? L.termMin : VIEWER_MIN);
/** The smallest a node gets: everything inside it folded into one Stack, plus its tab strip. */
function stackedMin(n) {
  if (n.type === "leaf") return leafMin(n);
  const all = leaves(n).map(leafMin);
  return { w: Math.max(...all.map((x) => x.w)), h: Math.max(...all.map((x) => x.h)) + TAB_H };
}
/** What a Split needs to stay a Split: its Cards side by side, each folded as far as it goes. */
function splitNeed(n) {
  const ks = n.kids.map(stackedMin), gaps = (ks.length - 1) * GAP;
  const sum = (k) => ks.reduce((a, x) => a + x[k], 0), max = (k) => Math.max(...ks.map((x) => x[k]));
  return n.type === "row" ? { w: sum("w") + gaps, h: max("h") } : { w: max("w"), h: sum("h") + gaps };
}
/** One rule per Split. A Split smaller than it needs shows its Cards (and those of every Split
 *  inside it, flattened with `display: contents`) in one grid cell, only the one used last
 *  visible. A Stack you made gets the same rules without a condition. */
function foldCSS() {
  const out = [];
  const walk = (n) => {
    if (n.type === "leaf") return;
    const N = `#stage .${n.id}`;
    const body = `
  ${N} > .tabs { display: flex; }
  ${N} > .kids { display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); }
  ${N} > .kids :is(.node, .kids, .slot) { display: contents; }
  ${N} > .kids :is(.tabs, .gutter) { display: none; }
  ${N} > .kids .card { grid-area: 1 / 1; }
  ${N} > .kids .card:not([data-l="${activeOf(n)}"]) { visibility: hidden; }
  ${N} > .kids .card:not([data-l="${activeOf(n)}"]) .hole { anchor-name: none !important; }`;
    if (n.type === "stack") out.push(body);
    else {
      const need = splitNeed(n);
      out.push(`@container ${n.id} (max-width: ${need.w - 0.5}px) or (max-height: ${need.h - 0.5}px) {${body}\n}`);
    }
    n.kids.forEach(walk);
  };
  walk(L.root);
  return out.join("\n");
}
/** The Splits folded when the Layout `n` has `w` × `h`, laid out as flexbox will: each Card grows
 *  by its share and stops at its minimum. */
function foldsAt(n, w, h, out = new Set()) {
  if (n.type === "leaf") return out;
  const need = n.type === "stack" ? null : splitNeed(n);
  if (!need || w < need.w - 0.5 || h < need.h - 0.5) { out.add(n.id); return out; }
  const row = n.type === "row", total = (row ? w : h) - (n.kids.length - 1) * GAP;
  const mins = n.kids.map((k) => stackedMin(k)[row ? "w" : "h"]), size = [], frozen = n.kids.map(() => false);
  for (let again = true; again;) {
    again = false;
    const free = total - size.reduce((a, x, i) => a + (frozen[i] ? x : 0), 0);
    const grow = n.sizes.reduce((a, x, i) => a + (frozen[i] ? 0 : x), 0);
    n.kids.forEach((_, i) => {
      if (frozen[i]) return;
      const v = (free * n.sizes[i]) / grow;
      if (v < mins[i]) { size[i] = mins[i]; frozen[i] = true; again = true; } else size[i] = v;
    });
  }
  n.kids.forEach((k, i) => foldsAt(k, row ? size[i] : w, row ? h : size[i], out));
  return out;
}
/** Whether putting `moving` (a node, or a new Card of `kind` when null) on side `zone` of `target`
 *  keeps it out of a folded Split, without squeezing another Split into folding, at the window's
 *  size now. Tried on a copy of the Layout. */
export function wouldFit(moving, target, zone, kind = "viewer") {
  const real = L.root, room = treeRoom();
  // A copy of the tree without the cards (which hold DOM elements), and their kind kept for sizes.
  const copy = (n) => (n.type === "leaf" ? { ...n, card: { kind: n.card.kind } } : { ...n, kids: n.kids.map(copy), sizes: [...n.sizes] });
  L.root = copy(real);
  try {
    let m = moving ? find(moving.id) : leaf({ kind }), t = find(target.id);
    if (moving) {
      const keep = t.type !== "leaf" ? leaves(t).find((l) => l.id !== m.id) : null;
      remove(m);
      if (!find(t.id)) t = keep ? find(keep.id) : L.root;
    }
    place(m, t, zone);
    const folded = foldsAt(L.root, room.w, room.h);
    for (let p = parentOf(m.id); p; p = parentOf(p.id)) if (folded.has(p.id)) return false;
    const before = foldsAt(real, room.w, room.h);
    return [...folded].every((id) => before.has(id) || find(id)?.type === "stack");
  } finally {
    L.root = real;
  }
}
const treeRoom = () => { const r = document.getElementById("tree").getBoundingClientRect(); return { w: r.width, h: r.height }; };

// ---------- PROTOTYPE (#29): previewing a drop ----------
/** Where every shown Card would be if `moving` (a node, or a new Viewer when null) dropped on side
 *  `zone` of `target`: tried on a copy of the Layout and laid out as flexbox and the fold rules
 *  will. Each entry: { id, label, rect, tabs (in a folded Split or Stack), moved }. */
export function protoPreview(moving, target, zone) {
  const real = L.root, mru = L.mru;
  const copy = (n) => (n.type === "leaf" ? { ...n, card: { kind: n.card.kind, label: n.card.label() } } : { ...n, kids: n.kids.map(copy), sizes: [...n.sizes] });
  L.root = copy(real);
  try {
    let m = moving ? find(moving.id) : leaf({ kind: "viewer", label: "new Viewer" }), t = find(target.id);
    if (moving) {
      const keep = t.type !== "leaf" ? leaves(t).find((l) => l.id !== m.id) : null;
      remove(m);
      if (!find(t.id)) t = keep ? find(keep.id) : L.root;
    }
    place(m, t, zone);
    L.mru = [m.id, ...mru.filter((x) => x !== m.id)];
    const tr = document.getElementById("tree").getBoundingClientRect(), out = [];
    rectsAt(L.root, tr.left, tr.top, tr.width, tr.height, out);
    return out.map((o) => ({ ...o, moved: o.id === m.id }));
  } finally {
    L.root = real;
    L.mru = mru;
  }
}
function rectsAt(n, x, y, w, h, out) {
  if (n.type === "leaf") { out.push({ id: n.id, label: n.card.label, rect: { left: x, top: y, width: w, height: h }, tabs: 0 }); return; }
  const need = n.type === "stack" ? null : splitNeed(n);
  if (!need || w < need.w - 0.5 || h < need.h - 0.5) {
    const a = find(activeOf(n));
    out.push({ id: a.id, label: a.card.label, rect: { left: x, top: y + TAB_H, width: w, height: h - TAB_H }, tabs: leaves(n).length });
    return;
  }
  const row = n.type === "row", total = (row ? w : h) - (n.kids.length - 1) * GAP;
  const mins = n.kids.map((k) => stackedMin(k)[row ? "w" : "h"]), size = [], frozen = n.kids.map(() => false);
  for (let again = true; again;) {
    again = false;
    const free = total - size.reduce((acc, v, i) => acc + (frozen[i] ? v : 0), 0);
    const grow = n.sizes.reduce((acc, v, i) => acc + (frozen[i] ? 0 : v), 0);
    n.kids.forEach((_, i) => {
      if (frozen[i]) return;
      const v = (free * n.sizes[i]) / grow;
      if (v < mins[i]) { size[i] = mins[i]; frozen[i] = true; again = true; } else size[i] = v;
    });
  }
  let at = row ? x : y;
  n.kids.forEach((k, i) => {
    if (row) rectsAt(k, at, y, size[i], h, out); else rectsAt(k, x, at, w, size[i], out);
    at += size[i] + GAP;
  });
}
/** Saves the Layout so a live preview can be undone: every node's kids and shares, and the order
 *  of use. */
export function protoSave() {
  const nodes = [];
  const walk = (n) => { if (n.type !== "leaf") { nodes.push([n, [...n.kids], [...n.sizes]]); n.kids.forEach(walk); } };
  walk(L.root);
  return { root: L.root, mru: [...L.mru], nodes };
}
export function protoRestore(saved) {
  for (const [n, kids, sizes] of saved.nodes) { n.kids = kids; n.sizes = sizes; }
  L.root = saved.root;
  L.mru = saved.mru;
  render();
}
/** Drops `moving` on side `zone` of `target` for real, as letting go does. */
export function protoApply(moving, target, zone) {
  const keep = target.type !== "leaf" ? leaves(target).find((l) => l !== moving) : null;
  remove(moving);
  if (!find(target.id)) target = keep || L.root;
  place(moving, target, zone);
  L.mru = [moving.id, ...L.mru.filter((x) => x !== moving.id)];
  render();
}

// ---------- drawing ----------
/** Draws the Layout, keeping every Card's element (and so the terminal) as it is. */
export function render() {
  document.getElementById("tree").replaceChildren(nodeEl(L.root));
  refresh();
}
/** Updates what depends only on which Card was used last: the fold rules, the focus and the
 *  tabs. */
export function refresh() {
  document.getElementById("folds").textContent = foldCSS();
  for (const l of leaves(L.root)) l.card.el.classList.toggle("focus", l.id === L.mru[0]);
  for (const tabs of document.querySelectorAll("#stage .tabs")) {
    const n = find(tabs.dataset.n);
    if (n) fillTabs(tabs, n);
  }
  L.onChange();
}
function nodeEl(n) {
  if (n.type === "leaf") return n.card.el;
  const kids = [], dim = n.type === "row" ? "width" : "height";
  n.kids.forEach((k, i) => {
    if (i && n.type !== "stack") kids.push(gutter(n, i));
    const style = `flex: ${n.sizes[i]} 1 0px;` + (n.type === "stack" ? "" : ` min-${dim}: ${stackedMin(k)[dim[0]]}px`);
    kids.push(h("div", { class: "slot", style }, nodeEl(k)));
  });
  const tabs = h("div", { class: "tabs", "data-n": n.id });
  fillTabs(tabs, n);
  return h("div", { class: `node ${n.type} ${n.id}`, style: `container-name: ${n.id}` }, tabs, h("div", { class: "kids" }, kids));
}
function fillTabs(tabs, n) {
  const active = activeOf(n);
  tabs.replaceChildren(...leaves(n).map((l) => h("div", { class: "tab" + (l.id === active ? " on" : ""), title: l.card.title(), onclick: () => touch(l.id),
    // PROTOTYPE (#29): a tab drags its Card out, as the Card's top bar does.
    onmousedown: (e) => { if (e.button === 0 && !e.target.closest("button")) { e.preventDefault(); startDrag(e, { node: l }, l.card.label()); } } },
    l.card.iconEl(), h("span", { class: "nm" }, l.card.label()), l.card.badges?.() ?? "",
    l.card.closable() ? h("button", { class: "x", title: "Close", onclick: (e) => { e.stopPropagation(); closeCard(l); } }, "✕") : "")));
}
function gutter(n, i) {
  const g = h("div", { class: "gutter", title: "Drag to resize" });
  g.addEventListener("mousedown", (e) => {
    e.preventDefault();
    const a = g.previousElementSibling, b = g.nextElementSibling, row = n.type === "row";
    const ra = a.getBoundingClientRect(), rb = b.getBoundingClientRect();
    const start = row ? ra.left : ra.top, px = row ? ra.width + rb.width : ra.height + rb.height, total = n.sizes[i - 1] + n.sizes[i];
    document.body.classList.add(row ? "resizing-x" : "resizing-y");
    g.classList.add("on");
    const move = (ev) => {
      const f = Math.min(0.95, Math.max(0.05, ((row ? ev.clientX : ev.clientY) - start) / px));
      n.sizes[i - 1] = total * f;
      n.sizes[i] = total * (1 - f);
      a.style.flexGrow = n.sizes[i - 1];
      b.style.flexGrow = n.sizes[i];
    };
    addEventListener("mousemove", move);
    addEventListener("mouseup", () => {
      removeEventListener("mousemove", move);
      document.body.classList.remove("resizing-x", "resizing-y");
      g.classList.remove("on");
      L.onChange();
    }, { once: true });
  });
  return g;
}
/** Wires a Card's element once: its top bar drags it, and using it marks it used. */
function attach(n) {
  const el = n.card.el;
  el.dataset.l = n.id;
  if (el.dataset.wired) return;
  el.dataset.wired = "1";
  el.querySelector(".head")?.addEventListener("mousedown", (e) => {
    if (e.button === 0 && !e.target.closest("button, .seg, input")) startDrag(e, { node: n }, n.card.label());
  });
  el.addEventListener("mousedown", () => touch(n.id), true);
  el.addEventListener("focusin", () => touch(n.id));
}

// ---------- dragging Cards around ----------
/** Where a drop at `x`, `y` would put `moving` (a node, or a new Viewer when null). */
function dropAt(x, y, moving) {
  const tree = document.getElementById("tree"), st = tree.getBoundingClientRect();
  const edge = [["left", x - st.left], ["right", st.right - x], ["top", y - st.top], ["bottom", st.bottom - y]]
    .filter(([, d]) => d < EDGE_ZONE).sort((a, b) => a[1] - b[1])[0];
  if (edge && !(moving && L.root.id === moving.id)) {
    return { target: L.root, zone: edge[0], rect: half(st, edge[0]), whole: true, fits: wouldFit(moving, L.root, edge[0]) };
  }
  const el = document.elementFromPoint(x, y)?.closest("#tree .card");
  if (!el) return null;
  const n = find(el.dataset.l);
  if (!n || n === moving) return null;
  const r = el.getBoundingClientRect(), rx = (x - r.left) / r.width, ry = (y - r.top) / r.height;
  const zone = rx > 0.3 && rx < 0.7 && ry > 0.3 && ry < 0.7 ? "center"
    : [["left", rx], ["right", 1 - rx], ["top", ry], ["bottom", 1 - ry]].sort((a, b) => a[1] - b[1])[0][0];
  // The outermost Split folded right now: CSS decided that, so ask the layout.
  let folded = null;
  for (let p = parentOf(n.id); p; p = parentOf(p.id)) {
    const kids = document.querySelector(`#stage .${p.id} > .kids`);
    if (kids && getComputedStyle(kids).display === "grid") folded = p;
  }
  const parent = parentOf(n.id);
  const target = zone === "center" ? (parent?.type === "stack" ? parent : n) : folded || (parent?.type === "stack" ? parent : n);
  if (moving && (target === moving || (leaves(target).length === 1 && leaves(target)[0] === moving))) return null;
  const tr = zone === "center" || target === n ? r : document.querySelector(`#stage .${target.id}`).getBoundingClientRect();
  return { target, zone, rect: zone === "center" ? tr : half(tr, zone), fits: zone === "center" || wouldFit(moving, target, zone) };
}
const half = (r, zone) => ({
  left: zone === "right" ? r.left + r.width / 2 : r.left, top: zone === "bottom" ? r.top + r.height / 2 : r.top,
  width: zone === "left" || zone === "right" ? r.width / 2 : r.width, height: zone === "top" || zone === "bottom" ? r.height / 2 : r.height,
});

/** Starts dragging from `e`: a Card (`{ node }`) or a file to open as a new Viewer (`{ file }`).
 *  Nothing happens until the mouse moves a few pixels; `onDragged` runs if it does. Returns a
 *  promise of whether it was a drag. */
export function startDrag(e, what, label, onDragged) {
  const x0 = e.clientX, y0 = e.clientY;
  let dragging = false, drop = null;
  const ghost = h("div", { class: "dragghost" }, what.file ? "＋ " : "", label);
  const zone = h("div", { class: "dropzone" }, h("span"));
  return new Promise((resolve) => {
    const move = (ev) => {
      if (!dragging && Math.hypot(ev.clientX - x0, ev.clientY - y0) < 6) return;
      if (!dragging) { dragging = true; onDragged?.(); document.body.append(ghost, zone); document.body.classList.add("dragging"); }
      ghost.style.left = ev.clientX + 12 + "px";
      ghost.style.top = ev.clientY + 12 + "px";
      drop = protoDropAt(ev.clientX, ev.clientY, what.node || null); // PROTOTYPE (#29)
      zone.style.display = drop && !drop.hideZone ? "flex" : "none"; // PROTOTYPE (#29)
      if (!drop) return;
      Object.assign(zone.style, { left: drop.rect.left + "px", top: drop.rect.top + "px", width: drop.rect.width + "px", height: drop.rect.height + "px" });
      zone.classList.toggle("nofit", !drop.fits);
      zone.firstChild.textContent = drop.label; // PROTOTYPE (#29)
    };
    addEventListener("mousemove", move);
    addEventListener("mouseup", () => {
      removeEventListener("mousemove", move);
      ghost.remove();
      zone.remove();
      protoDragEnd(); // PROTOTYPE (#29)
      document.body.classList.remove("dragging");
      resolve(dragging);
      if (!dragging || !drop) return;
      let { target } = drop;
      if (what.node) {
        const m = what.node, keep = target.type !== "leaf" ? leaves(target).find((l) => l !== m) : null;
        remove(m);
        if (!find(target.id)) target = keep || L.root;
        place(m, target, drop.zone);
        L.mru = [m.id, ...L.mru.filter((x) => x !== m.id)];
        render();
      } else {
        addCard(L.newViewer(what.file), { beside: target, zone: drop.zone });
      }
    }, { once: true });
  });
}
