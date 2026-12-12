// Where a dragged Card can go, and what the window will look like once it's there (#29).
//
// While a Card (or a file, as a new Viewer) is dragged, the split button's pictures show where it
// can go: five on the Card under the pointer (its four sides, and the middle for a tab), and four
// dashed ones at the window's edges, which put it beside everything. Only a drop on a picture
// counts. While the pointer is on one, outlines show where every Card will be after the drop, the
// dropped one in pink. The split button's fan shows the same outlines for its choices, and a Card
// that opens without taking Focus flashes one on the place it landed in (ADR 0018).

import { h } from "./dom.js";
import { L, find, parentOf, leaves, nodeOfCard, besideTarget, preview, shownStack } from "./layout.js";

/** A picture's box, in px: the fan's picture with room around it to scale up. */
const PIC_W = 40, PIC_H = 32;
/** Space between the pictures on a Card. */
const PIC_GAP = 6;
/** How far the window's pictures sit in from its edges. */
const EDGE_INSET = 4;
/** How long outlines take to fade out, as in style.css (`.outlines`). */
const FADE_MS = 160;
/** How long a landing outline stays before it fades: long enough to catch the eye. */
const FLASH_MS = 900;

/** A little picture of a drop on side `zone`: the Card, and a pink one arriving on that side or as
 *  a tab. The split button's fan shows the same ones. */
export const picture = (zone) => h("span", { class: `pic z-${zone}` }, h("i", { class: "old" }), h("i", { class: "new" }), h("i", { class: "tabs" }, h("b"), h("b")));

// ---------- the pictures ----------
let markers = null;

/** The Card under `x`, `y`: its node and element. */
function cardAt(x, y) {
  const el = document.elementFromPoint(x, y)?.closest("#tree .card");
  const n = el && find(el.dataset.l);
  return n ? { n, el } : null;
}
function marker(zone, left, top, whole) {
  return h("div", { class: "marker" + (whole ? " whole" : ""), "data-zone": zone, style: `left:${left}px;top:${top}px;width:${PIC_W}px;height:${PIC_H}px` }, picture(zone));
}
/** Shows the window's pictures, and the Card `card`'s if there is one; redrawn only when that Card
 *  changes. */
function showMarkers(card) {
  if (!markers) { markers = h("div", { class: "markers" }); document.body.append(markers); }
  const key = card ? card.n.id : "-";
  if (markers.dataset.key === key) return;
  markers.dataset.key = key;
  const st = document.getElementById("tree").getBoundingClientRect();
  const mx = st.left + st.width / 2 - PIC_W / 2, my = st.top + st.height / 2 - PIC_H / 2;
  const kids = [
    marker("left", st.left + EDGE_INSET, my, true), marker("right", st.right - PIC_W - EDGE_INSET, my, true),
    marker("top", mx, st.top + EDGE_INSET, true), marker("bottom", mx, st.bottom - PIC_H - EDGE_INSET, true),
  ];
  if (card) {
    const r = card.el.getBoundingClientRect(), cx = r.left + r.width / 2 - PIC_W / 2, cy = r.top + r.height / 2 - PIC_H / 2;
    const dx = PIC_W + PIC_GAP, dy = PIC_H + PIC_GAP;
    kids.push(marker("center", cx, cy), marker("left", cx - dx, cy), marker("right", cx + dx, cy), marker("top", cx, cy - dy), marker("bottom", cx, cy + dy));
  }
  markers.replaceChildren(...kids);
}

/** What a drop on side `zone` of Card `n` targets: its Stack if it's in one; beside it, the
 *  outermost folded Split around it if one is folded, so the drop lands beside what you see. */
function targetOf(n, zone) {
  const own = besideTarget(n);
  if (zone === "center") return own;
  return shownStack(n) || own;
}

/** Where a drop at `x`, `y` would put `moving` (a node, or a new Viewer named `label` when null):
 *  `{ target, zone }` for the picture under the pointer, or null off the pictures. Shows the
 *  pictures, and outlines of where every Card will be. */
export function dropAt(x, y, moving, label) {
  const card = cardAt(x, y);
  // A Card can't go beside itself, but a tab can leave its Stack: there the pictures stay.
  showMarkers(card && (card.n !== moving || parentOf(moving.id)) ? card : null);
  let on = null;
  for (const m of markers.children) {
    const r = m.getBoundingClientRect(), hit = x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
    m.classList.toggle("on", hit);
    if (hit) on = m;
  }
  const zone = on?.dataset.zone;
  const target = !on ? null : on.classList.contains("whole") ? L.root : targetOf(card.n, zone);
  const pointless = !target || (moving && (target === moving || (leaves(target).length === 1 && leaves(target)[0] === moving)));
  const drop = pointless ? null : { target, zone };
  showOutlines(drop && preview(moving, target, zone, { kind: "viewer", label }));
  return drop;
}

/** The drag ended: the pictures and outlines go. */
export function dragEnd() {
  showOutlines(null);
  markers?.remove();
  markers = null;
}

// ---------- outlines ----------
let outlines = null;

/** Shows `places` (from `preview`) as outlines, or fades them out when null. There's one outline per
 *  place, kept from one preview to the next, so outlines glide to their new places. The pink place
 *  takes the pink outline: a new Card gets a new id in every preview, so the fan's choices share no
 *  Card with it. Then each place takes the outline that shares the most Cards with it, lone Cards
 *  first, so a Stack whose shown Card changes keeps one outline rather than two cross-fading. A new
 *  outline starts where its Card is now, or fades in for a Card not yet open. */
function showOutlines(places, { fan = false } = {}) {
  if (!places) {
    if (!outlines || outlines.classList.contains("leaving")) return;
    const layer = outlines;
    layer.classList.add("leaving");
    layer.leaveTimer = setTimeout(() => { layer.remove(); if (outlines === layer) outlines = null; }, FADE_MS);
    return;
  }
  if (outlines?.classList.contains("leaving")) {
    clearTimeout(outlines.leaveTimer);
    outlines.classList.remove("leaving");
  }
  if (!outlines) { outlines = h("div", { class: "outlines" }); document.body.append(outlines); }
  outlines.classList.toggle("fan", fan);
  const box = (r) => `left:${r.left}px;top:${r.top}px;width:${r.width}px;height:${r.height}px`;
  const free = [...outlines.querySelectorAll(".outline:not(.gone)")];
  const order = (o) => (o.moved ? -1 : o.members.length);
  for (const o of [...places].sort((a, b) => order(a) - order(b))) {
    let el = o.moved ? free.find((f) => f.classList.contains("moved")) : null, most = 0;
    if (!el) for (const f of free) {
      const shared = o.members.filter((id) => f.members.includes(id)).length;
      if (shared > most) { el = f; most = shared; }
    }
    if (el) free.splice(free.indexOf(el), 1);
    else {
      const now = o.members.map((id) => document.querySelector(`#tree .card[data-l="${id}"]`)?.getBoundingClientRect()).find((r) => r?.width);
      el = h("div", { class: "outline" + (now ? "" : " fresh"), style: box(now || o.rect) }, h("span"));
      outlines.append(el);
      el.getBoundingClientRect(); // so the move below glides from here
      if (!now) requestAnimationFrame(() => el.classList.add("in"));
    }
    el.members = o.members;
    el.classList.toggle("moved", o.moved);
    el.firstChild.textContent = o.label + (o.tabs ? `  · ${o.tabs} tabs` : "");
    el.style.cssText = box(o.rect);
  }
  for (const f of free) { f.classList.add("gone"); setTimeout(() => f.remove(), FADE_MS); }
}

// ---------- the split button's fan, and the prompt bar's new Terminals ----------
/** Outlines where every Card will be if a new Card (`fresh`: `{ kind, label }`, a Search unless
 *  said) goes on side `zone` of `card`: beside its Stack if it's in one, as the fan and the prompt
 *  bar's select put it. */
export function fanPreview(card, zone, fresh = { kind: "search", label: "Search" }) {
  const n = nodeOfCard(card);
  if (n) showOutlines(preview(null, besideTarget(n), zone, fresh), { fan: true });
}
/** The fan's outlines go. */
export const fanPreviewEnd = () => showOutlines(null);

// ---------- where a Card landed ----------
/** Flashes the pink outline on `rect`, named `label`: where a Card that didn't take Focus landed
 *  (ADR 0018). It sits apart from the drop previews, so a drag at the same time keeps its own. */
export function flashPlace(rect, label) {
  const layer = h("div", { class: "outlines landed" },
    h("div", { class: "outline moved", style: `left:${rect.left}px;top:${rect.top}px;width:${rect.width}px;height:${rect.height}px` }, h("span", {}, label)));
  document.body.append(layer);
  setTimeout(() => {
    layer.classList.add("leaving");
    setTimeout(() => layer.remove(), FADE_MS);
  }, FLASH_MS);
}
