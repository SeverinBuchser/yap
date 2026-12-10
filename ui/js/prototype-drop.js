// PROTOTYPE (#29), throwaway: dropping a dragged Card on markers. While dragging, five markers
// (the split button's pictures) sit on the Card under the pointer: its four sides and a tab. Four
// more at the window's edges put it beside everything. Only a drop on a marker counts. Beside a
// Card in a folded Split, a drop targets the outermost folded Split.  Lives on the branch prototype/29-drop-designs only.

import { h } from "./dom.js";
import { L, find, parentOf, leaves, wouldFit, protoPreview, nodeOfCard } from "./layout.js";

// While the pointer is on a picture, outlines show where every Card will be, the dropped one in
// pink. The split button's fan shows the same outlines while one of its choices is hovered.
// ---------- shared ----------
const nameOf = (n) => n.type === "leaf" ? n.card.label()
  : n.type === "stack" ? `${leaves(n).length} tabs` : `${leaves(n).length} Cards`;
const half = (r, zone) => ({
  left: zone === "right" ? r.left + r.width / 2 : r.left, top: zone === "bottom" ? r.top + r.height / 2 : r.top,
  width: zone === "left" || zone === "right" ? r.width / 2 : r.width, height: zone === "top" || zone === "bottom" ? r.height / 2 : r.height,
});
const rectOf = (n) => (n.type === "leaf" ? n.card.el : document.querySelector(`#stage .${n.id}`)).getBoundingClientRect();
function cardAt(x, y) {
  const el = document.elementFromPoint(x, y)?.closest("#tree .card");
  const n = el && find(el.dataset.l);
  return n ? { n, el } : null;
}
/** What a drop on side `zone` of Card `n` targets: its Stack if it's in one; beside it, the
 *  outermost folded Split around it, if one is folded. */
function targetOf(n, zone) {
  const parent = parentOf(n.id), own = parent?.type === "stack" ? parent : n;
  if (zone === "center") return own;
  let folded = null;
  for (let p = parentOf(n.id); p; p = parentOf(p.id)) {
    const kids = document.querySelector(`#stage .${p.id} > .kids`);
    if (kids && getComputedStyle(kids).display === "grid") folded = p;
  }
  return folded || own;
}
function drop(target, zone, moving, extra = {}) {
  if (moving && (target === moving || (leaves(target).length === 1 && leaves(target)[0] === moving))) return null;
  const r = rectOf(target), fits = zone === "center" || wouldFit(moving, target, zone);
  const where = zone === "center" ? `tab with ${nameOf(target)}` : extra.whole ? `${zone} of everything` : `${zone} of ${nameOf(target)}`;
  return { target, zone, rect: zone === "center" ? r : half(r, zone), fits, whole: !!extra.whole, label: fits ? where : `${where}: no room yet, a tab until there is` };
}
// ---------- the markers ----------
const M = 40, MH = 32, MGAP = 6;
let markers = null;
/** The split button's pictures (splitmenu.js), with left and top added: the Card, and a pink one
 *  arriving on that side or as a tab. Hovering a marker plays it. */
const picture = (zone) => h("span", { class: `pic z-${zone}` }, h("i", { class: "old" }), h("i", { class: "new" }), h("i", { class: "tabs" }, h("b"), h("b")));
function markerEl(zone, left, top, whole) {
  return h("div", { class: "p29-marker" + (whole ? " whole" : ""), "data-zone": zone, style: `left:${left}px;top:${top}px;width:${M}px;height:${MH}px` }, picture(zone));
}
function paintMarkers(card) {
  if (!markers) { markers = h("div", { class: "p29-markers" }); document.body.append(markers); }
  const key = card ? card.n.id : "";
  if (markers.dataset.key !== key || !markers.childElementCount) {
    markers.dataset.key = key;
    const kids = [];
    const st = document.getElementById("tree").getBoundingClientRect();
    const mx = st.left + st.width / 2 - M / 2, my = st.top + st.height / 2 - MH / 2;
    kids.push(markerEl("left", st.left + 4, my, true), markerEl("right", st.right - M - 4, my, true),
      markerEl("top", mx, st.top + 4, true), markerEl("bottom", mx, st.bottom - MH - 4, true));
    if (card) {
      const r = card.el.getBoundingClientRect(), cx = r.left + r.width / 2 - M / 2, cy = r.top + r.height / 2 - MH / 2;
      const dx = M + MGAP, dy = MH + MGAP;
      kids.push(markerEl("center", cx, cy), markerEl("left", cx - dx, cy), markerEl("right", cx + dx, cy), markerEl("top", cx, cy - dy), markerEl("bottom", cx, cy + dy));
    }
    markers.replaceChildren(...kids);
  }
}
let outlines = null;

/** Where a drop at `x`, `y` would put `moving`: the marker under the pointer, if any. Outlines
 *  show where every Card will then be. */
export function protoDropAt(x, y, moving) {
  const d = markerDrop(x, y, moving);
  showOutlines(d && protoPreview(moving, d.target, d.zone));
  return d && { ...d, hideZone: true };
}
/** Shows `list` (from protoPreview) as outlines, or hides them when null. An outline is kept per
 *  Card and glides to its new place when the preview changes; a new one starts where its Card is
 *  now (or fades in, for a Card not yet open), and the layer fades out when hidden. */
function showOutlines(list, fan = false) {
  if (!list) {
    if (!outlines || outlines.dataset.leaving) return;
    const layer = outlines;
    layer.dataset.leaving = "1";
    layer.classList.add("leaving");
    layer.leaveTimer = setTimeout(() => { layer.remove(); if (outlines === layer) outlines = null; }, 160);
    return;
  }
  if (outlines?.dataset.leaving) {
    clearTimeout(outlines.leaveTimer);
    delete outlines.dataset.leaving;
    outlines.classList.remove("leaving");
  }
  if (!outlines) { outlines = h("div", { class: "p29-outlines" }); document.body.append(outlines); }
  outlines.classList.toggle("fan", fan);
  const box = (r) => `left:${r.left}px;top:${r.top}px;width:${r.width}px;height:${r.height}px`;
  // One outline per place: each new place takes the outline that shares the most Cards with it, so
  // a Stack whose shown Card changes keeps one outline that glides, not two that cross-fade. Single
  // Cards pick first, so they keep their own outline.
  const free = [...outlines.querySelectorAll(".p29-out:not(.gone)")];
  const items = [...list].sort((a, b) => a.members.length - b.members.length);
  for (const o of items) {
    let best = null, score = 0;
    for (const el of free) {
      const shared = o.members.filter((id) => el.members.includes(id)).length;
      if (shared > score) { best = el; score = shared; }
    }
    let el = best;
    if (el) free.splice(free.indexOf(el), 1);
    else {
      const now = o.members.map((id) => document.querySelector(`#tree .card[data-l="${id}"]`)?.getBoundingClientRect()).find((r) => r && r.width);
      el = h("div", { class: "p29-out" + (now ? "" : " fresh"), style: box(now || o.rect) }, h("span"));
      outlines.append(el);
      el.getBoundingClientRect(); // so the move below transitions
      if (!now) requestAnimationFrame(() => el.classList.add("in"));
    }
    el.members = o.members;
    el.classList.toggle("moved", o.moved);
    el.firstChild.textContent = o.label + (o.tabs ? `  · ${o.tabs} tabs` : "");
    el.style.cssText = box(o.rect);
  }
  // Outlines no place took fade out and go.
  for (const el of free) { el.classList.add("gone"); setTimeout(() => el.remove(), 160); }
}
function markerDrop(x, y, moving) {
  const c = cardAt(x, y);
  paintMarkers(c && c.n !== moving ? c : null);
  let hitM = null;
  for (const m of markers.children) {
    const r = m.getBoundingClientRect(), on = x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
    m.classList.toggle("on", on);
    if (on) hitM = m;
  }
  if (!hitM) return null;
  const zone = hitM.dataset.zone;
  if (hitM.classList.contains("whole")) return moving && L.root.id === moving.id ? null : drop(L.root, zone, moving, { whole: true });
  return drop(targetOf(c.n, zone), zone, moving);
}

/** The drag ended. */
export function protoDragEnd() {
  showOutlines(null);
  markers?.remove();
  markers = null;
}

// ---------- the split button's fan ----------
/** Shows where every Card will be if the fan's choice `zone` adds a Search by `card`: beside its
 *  Stack if it's in one, as the fan does. */
export function protoFanPreview(card, zone) {
  const n = nodeOfCard(card);
  if (!n) return;
  const p = parentOf(n.id), target = p?.type === "stack" ? p : n;
  showOutlines(protoPreview(null, target, zone, { kind: "search", label: "Search" }), true);
}
export const protoFanPreviewEnd = () => showOutlines(null);
