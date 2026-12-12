// The Layout: Cards in Splits and Stacks. The Layout you arranged is never changed by resizing:
// each Split is a CSS size container, and a rule written per Split (in <style id="folds">) folds it
// into a Stack while its Cards don't fit. Resizing the window runs no script.
//
// A node is { id, type: "leaf", card } or { id, type: "row" | "col" | "stack", kids, sizes }.
// A card is a Terminal, a Viewer, a Search, the Find Card, the Settings Card or a Plugin's (the History's among them):
// { kind, el, closable(), label(), iconEl(), title(), saved(), badges?(), waited?(), loose?, keep?(), dispose?() },
// kind being "terminal", "viewer", "search", "find", "settings" or "plugin"; `badges()` gives what its tab shows after
// the name (an Agent's dot, a mark while an Agent waits on it), `saved()` what's saved of it, or null when it doesn't
// come back, `waited()` whether something waits on it (`--wait`), and `loose` whether it's the Loose Viewer, which
// `keep()` keeps.
//
// A Card opened without a place picked goes to its Home and never covers its Opener (ADR 0018): `openCard`.

import { h } from "./dom.js";
import { dropAt, dragEnd, flashPlace } from "./drop.js";

/** The gap between Cards, in px, as in style.css (`--gap`). */
export const GAP = 8;
/** Height of a Stack's tab strip, margin included, as in style.css (`.node > .tabs`). */
export const TAB_H = 36;
/** Size a Viewer needs to be readable: a toolbar, a few lines, and room for its controls. */
export const VIEWER_MIN = { w: 420, h: 280 };

let nextId = 0;
const leaf = (card) => ({ id: "c" + ++nextId, type: "leaf", card });
const split = (type, kids, sizes) => ({ id: "n" + ++nextId, type, kids, sizes: sizes || kids.map(() => 1) });

/** The Layout; the Cards from most to least recently used (`mru`, Focus first); and from most to
 *  least recently brought forward (`front`), which says what each Stack shows: a Card a command
 *  opens is shown in its Stack without taking Focus (ADR 0018). `lastCard()` makes the Card that
 *  takes the place of the last one when it closes. */
export const L = { root: null, mru: [], front: [], termMin: { w: 520, h: 280 }, onChange: () => {}, newViewer: null, lastCard: null };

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
  L.front = [...L.mru];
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
/** What a Stack shows: the Card inside it brought forward last, by using it or opening it there. */
const activeOf = (n) => { const ids = leaves(n).map((l) => l.id); return L.front.find((id) => ids.includes(id)) || ids[0]; };
/** Marks the Card of `id` used: it has Focus, and its Stack shows it. */
function use(id) {
  L.mru = [id, ...L.mru.filter((x) => x !== id)];
  forward(id);
}
/** Brings the Card of `id` forward in its Stack, leaving Focus where it is. */
function forward(id) {
  L.front = [id, ...L.front.filter((x) => x !== id)];
}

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
  // Halves (#29): the new Split shares its place evenly, so `m` takes half of `target` and no
  // other Card changes size. A tab takes no room at all. What a drop previews is then what it does.
  L.root = normalize(L.root);
}
/** Where a Card next to `n` goes: beside the whole Stack when `n` is in one. */
export const besideTarget = (n) => { const p = parentOf(n.id); return p && p.type === "stack" ? p : n; };

/** Marks the Card of `id` used, and shows it if it's in a Stack. */
export function touch(id) {
  if (L.mru[0] === id && L.front[0] === id) return;
  use(id);
  refresh();
}

/** Shows the Card of node `n` in its Stack without giving it Focus, and outlines the place it's in
 *  (ADR 0018): a command showed it, and what you type keeps going where it went. */
export function showCard(n) {
  forward(n.id);
  refresh();
  flash(n);
}

/** Adds `card` as a new Card on side `zone` of `beside` (a node), where you put it: the split
 *  button, a drop, the prompt bar's new Terminal. It takes Focus. */
export function addCard(card, { beside, zone }) {
  const n = leaf(card);
  attach(n);
  place(n, besideTarget(beside), zone);
  use(n.id);
  born(card);
  render();
  return n;
}

/** Opens `card` as a new Card where you didn't pick a place (ADR 0018): a tab at its Home, else, with
 *  no Home, beside `opener` (the node it was opened from), else beside the Card with Focus, on that
 *  place's long side. With `focus` it takes Focus, as a Card you open yourself does; else it's shown
 *  in its Stack and its place is outlined, as for a command that doesn't wait. */
export function openCard(card, { opener = null, focus = true } = {}) {
  const n = leaf(card);
  attach(n);
  const home = homeOf(card.kind === "terminal", opener);
  if (home) place(n, home, "center");
  else {
    const anchor = opener ?? focused();
    const target = anchor ? placeOf(anchor) : L.root;
    place(n, target, longSide(target));
  }
  if (focus) use(n.id);
  else {
    // Used just after the Card with Focus: the next Card finds its Home with it.
    L.mru = [...L.mru.slice(0, 1), n.id, ...L.mru.slice(1)];
    forward(n.id);
  }
  born(card);
  render();
  if (focus) { if (!card.focus) document.activeElement?.blur(); }
  else flash(n);
  return n;
}

/** Plays the animation of a Card that just opened. */
function born(card) {
  card.el.classList.add("born");
  card.el.addEventListener("animationend", () => card.el.classList.remove("born"), { once: true });
}

/** The place you see node `n` in: the Stack it shows in, folded or made, else `n` alone. */
const placeOf = (n) => shownStack(n) ?? besideTarget(n);

/** A new Card's Home (ADR 0018): the place of the Card used last that's a Terminal when `terminal`,
 *  else that isn't one, as a tab: its own Stack, or the Card alone, which becomes one, never a Split
 *  folded around it. A place holding `opener`, or a Card something waits on, as you see it, is
 *  skipped: the new Card would cover it. None when no place is left. */
function homeOf(terminal, opener) {
  const covered = new Set();
  for (const l of leaves(L.root)) {
    if (l !== opener && !l.card.waited?.()) continue;
    for (const c of leaves(placeOf(l))) covered.add(c.id);
  }
  for (const id of L.mru) {
    const n = find(id);
    if (n && (n.card.kind === "terminal") === terminal && !covered.has(id)) return besideTarget(n);
  }
  return null;
}

/** The long side of node `n` as it's drawn: right when it's wider than tall, else below (#29). */
function longSide(n) {
  const r = elementOf(n)?.getBoundingClientRect();
  return r && r.height > r.width ? "bottom" : "right";
}

/** The element node `n` is drawn as: its Card's, or its Split's or Stack's. */
const elementOf = (n) => (n.type === "leaf" ? n.card.el : document.querySelector(`#stage .${n.id}`));

/** Outlines the place node `n` landed in, as the drop previews draw it (#29), so a Card that didn't
 *  take Focus is found in a folded place or far along a tab strip. */
function flash(n) {
  const r = elementOf(placeOf(n))?.getBoundingClientRect();
  if (r?.width) flashPlace(r, n.card.label());
}

/** Puts `card` in the place of node `n`'s Card, which goes away: a Search turning into what was
 *  picked in it. */
export function replaceCard(n, card) {
  n.card.dispose?.();
  n.card = card;
  attach(n);
  use(n.id);
  card.el.classList.add("filled");
  card.el.addEventListener("animationend", () => card.el.classList.remove("filled"), { once: true });
  render();
}

/** The outermost node around `n` that shows as a Stack: a Stack, or a Split folded for want of
 *  room. None when `n` shows on its own. */
export function shownStack(n) {
  let stack = null;
  for (let p = parentOf(n.id); p; p = parentOf(p.id)) {
    // CSS decides what's folded, so ask the page.
    const kids = document.querySelector(`#stage .${p.id} > .kids`);
    if (kids && getComputedStyle(kids).display === "grid") stack = p;
  }
  return stack;
}

/** The Card that fills node `n`'s place when it closes (#33), going by what you see: in a Stack
 *  the tab to its right, else to its left; in a Split the Card before it, else after it, or the
 *  one used last inside that sibling. */
function successor(n) {
  const stack = shownStack(n);
  if (stack) {
    const tabs = leaves(stack), i = tabs.indexOf(n);
    return tabs[i + 1] ?? tabs[i - 1] ?? null;
  }
  const p = parentOf(n.id);
  if (!p) return null;
  const i = p.kids.indexOf(n), sibling = p.kids[i - 1] ?? p.kids[i + 1];
  return sibling ? find(activeOf(sibling)) : null;
}

/** Gives node `n`'s Card Focus, and the keyboard with it: a Terminal gets the cursor. */
export function giveFocus(n) {
  use(n.id);
  refresh();
  if (n.card.focus) n.card.focus();
  // A Card without a field of its own hears keys through the page, as the Card used last.
  else document.activeElement?.blur();
}

/** Closes the Card of node `n`, unless it can't be closed. If it had Focus, the Card that fills its
 *  place gets it; a Card closing elsewhere, such as a Terminal whose Program exited, leaves Focus
 *  where it is. A Search takes the place of the last one. */
export function closeCard(n) {
  if (!n.card.closable()) return;
  if (n === L.root) {
    n.card.el.remove();
    replaceCard(n, L.lastCard());
    n.card.focus?.();
    return;
  }
  const next = L.mru[0] === n.id ? successor(n) : null;
  remove(n);
  L.mru = L.mru.filter((x) => x !== n.id);
  L.front = L.front.filter((x) => x !== n.id);
  n.card.dispose?.();
  n.card.el.remove();
  render();
  if (next) giveFocus(next);
}

/** Whether all that's left is the Search that took the last Card's place: ⌘W then closes the
 *  window (#33). */
export const onlySearchLeft = () => L.root.type === "leaf" && L.root.card.kind === "search";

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
/** How a Split `n` with `w` × `h` shares its room, as flexbox will: each Card grows by its share
 *  and stops at its minimum. Gives each kid's width (in a row) or height (in a column). */
function shares(n, w, h) {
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
  return size;
}
/** Whether node `n` shows as a Stack at `w` × `h`: it is one, or it's a Split folded for want of room. */
function foldedAt(n, w, h) {
  if (n.type === "stack") return true;
  const need = splitNeed(n);
  return w < need.w - 0.5 || h < need.h - 0.5;
}
/** Every place the Layout `n` shows when laid out in the box `x`, `y`, `w`, `h`: a Card, or a
 *  Stack showing the Card in it used last. Each is `{ id, members, label, rect, tabs }`: the Card
 *  shown, every Card in that place, the shown Card's label, where it is, and how many tabs (0 for
 *  a lone Card). */
function placesAt(n, x, y, w, h, out = []) {
  if (n.type === "leaf") {
    out.push({ id: n.id, members: [n.id], label: n.card.label, rect: { left: x, top: y, width: w, height: h }, tabs: 0 });
    return out;
  }
  if (foldedAt(n, w, h)) {
    const shown = find(activeOf(n)), members = leaves(n).map((l) => l.id);
    out.push({ id: shown.id, members, label: shown.card.label, rect: { left: x, top: y + TAB_H, width: w, height: h - TAB_H }, tabs: members.length });
    return out;
  }
  const row = n.type === "row", size = shares(n, w, h);
  let at = row ? x : y;
  n.kids.forEach((k, i) => {
    if (row) placesAt(k, at, y, size[i], h, out); else placesAt(k, x, at, w, size[i], out);
    at += size[i] + GAP;
  });
  return out;
}
/** Runs `fn(m, t)` on a copy of the Layout with `moving` (a node, or else a new Card `fresh`) put
 *  on side `zone` of `target`, `m` and `t` being their copies, and puts the real Layout back. The
 *  copy's Cards are `{ kind, label }`: the real ones hold DOM elements. */
function tryPlacing(moving, target, zone, fresh, fn) {
  const real = L.root, mru = L.mru, front = L.front;
  const copy = (n) => (n.type === "leaf" ? { ...n, card: { kind: n.card.kind, label: n.card.label?.() } } : { ...n, kids: n.kids.map(copy), sizes: [...n.sizes] });
  L.root = copy(real);
  try {
    const m = moving ? find(moving.id) : leaf(fresh);
    let t = find(target.id);
    if (moving) {
      const keep = t.type !== "leaf" ? leaves(t).find((l) => l.id !== m.id) : null;
      remove(m);
      if (!find(t.id)) t = keep ? find(keep.id) : L.root;
    }
    place(m, t, zone);
    L.mru = [m.id, ...mru.filter((x) => x !== m.id)];
    L.front = [m.id, ...front.filter((x) => x !== m.id)];
    return fn(m, real);
  } finally {
    L.root = real;
    L.mru = mru;
    L.front = front;
  }
}
/** Where every place of the window would be, laid out at its size now, if `moving` (a node, or a
 *  new Card `fresh`, `{ kind, label }`, when null) went on side `zone` of `target`. Moves no real
 *  Card: moving a Plugin's Card reloads its page (ADR 0009). Each place is as `placesAt` gives it,
 *  with `moved` when it holds the Card placed. */
export function preview(moving, target, zone, fresh = { kind: "viewer", label: "Viewer" }) {
  const tr = document.getElementById("tree").getBoundingClientRect();
  return tryPlacing(moving, target, zone, fresh, (m) =>
    placesAt(L.root, tr.left, tr.top, tr.width, tr.height).map((o) => ({ ...o, moved: o.members.includes(m.id) })));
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
  tabs.replaceChildren(...leaves(n).map((l) => h("div", { class: "tab" + (l.id === active ? " on" : "") + (l.card.loose ? " loose" : ""), "data-l": l.id, title: l.card.title(),
    // Picking a tab gives its Card the keyboard too, or keys would go on to the Card it hid.
    onclick: () => giveFocus(l),
    ondblclick: () => l.card.keep?.(),
    // A tab drags its Card, as the Card's top bar does; a click without moving still shows it.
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
    if (e.button !== 0 || e.target.closest("button, .seg, input")) return;
    // Else the press starts a text selection before the drag does (#27).
    e.preventDefault();
    startDrag(e, { node: n }, n.card.label());
  });
  el.addEventListener("mousedown", () => touch(n.id), true);
  el.addEventListener("focusin", () => touch(n.id));
}

// ---------- dragging Cards around ----------
/** Starts dragging from `e`: a Card (`{ node }`) or a file to open as a new Viewer (`{ file }`).
 *  Nothing happens until the mouse moves a few pixels; `onDragged` runs if it does. While dragging,
 *  `drop.js` shows where it can go; only a drop on one of its pictures counts. Returns a promise
 *  of whether it was a drag. */
export function startDrag(e, what, label, onDragged) {
  const x0 = e.clientX, y0 = e.clientY;
  let dragging = false, drop = null;
  const ghost = h("div", { class: "dragghost" }, what.file ? "＋ " : "", label);
  return new Promise((resolve) => {
    const move = (ev) => {
      if (!dragging && Math.hypot(ev.clientX - x0, ev.clientY - y0) < 6) return;
      if (!dragging) {
        dragging = true;
        // Dragging the Loose Viewer somewhere keeps it.
        what.node?.card.keep?.();
        onDragged?.();
        getSelection()?.removeAllRanges();
        document.body.append(ghost);
        document.body.classList.add("dragging");
      }
      ghost.style.left = ev.clientX + 12 + "px";
      ghost.style.top = ev.clientY + 12 + "px";
      drop = dropAt(ev.clientX, ev.clientY, what.node || null, label);
    };
    addEventListener("mousemove", move);
    addEventListener("mouseup", () => {
      removeEventListener("mousemove", move);
      ghost.remove();
      dragEnd();
      document.body.classList.remove("dragging");
      resolve(dragging);
      if (!dragging || !drop) return;
      let { target } = drop;
      if (what.node) {
        const m = what.node, keep = target.type !== "leaf" ? leaves(target).find((l) => l !== m) : null;
        remove(m);
        if (!find(target.id)) target = keep || L.root;
        place(m, target, drop.zone);
        use(m.id);
        render();
      } else {
        addCard(L.newViewer(what.file), { beside: target, zone: drop.zone });
      }
    }, { once: true });
  });
}
