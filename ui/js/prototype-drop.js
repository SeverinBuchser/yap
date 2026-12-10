// PROTOTYPE (#29), throwaway: dropping a dragged Card on markers. While dragging, five markers
// (the split button's pictures) sit on the Card under the pointer: its four sides and a tab. Four
// more at the window's edges put it beside everything. Only a drop on a marker counts. Beside a
// Card in a folded Split, a drop targets the outermost folded Split.  Lives on the branch prototype/29-drop-designs only.

import { h } from "./dom.js";
import { L, find, parentOf, leaves, wouldFit, protoPreview, protoSave, protoRestore, protoApply } from "./layout.js";

// ---------- variants: how the end result is shared and shown, switched from a bar ----------
//   sharing  even:   as today, a drop makes room in every Split around it (makeRoom).
//            halves: a drop takes exactly half of its target, and nothing else changes size.
//   preview  area:     the highlighted area under the picture (as before).
//            outlines: an outline of where every Card will be, the dropped one highlighted.
//            live:     the Layout really changes while the pointer is on a picture, and goes back
//                      when it leaves.
const V = { sharing: localStorage.getItem("proto29.sharing") || "even", preview: localStorage.getItem("proto29.preview") || "area" };
/** Whether a drop takes half its target and leaves everything else as it is. */
export const protoHalves = () => V.sharing === "halves";

export function mountSwitcher() {
  const btn = (key, values, title) => {
    const b = h("button", { class: "p29-fold", title });
    const paint = () => { b.textContent = `${key}: ${V[key]}`; };
    b.onclick = () => { V[key] = values[(values.indexOf(V[key]) + 1) % values.length]; localStorage.setItem("proto29." + key, V[key]); paint(); };
    paint();
    return b;
  };
  document.body.append(h("div", { class: "p29-bar" },
    btn("sharing", ["even", "halves"], "How a drop shares room"), btn("preview", ["area", "outlines", "live"], "What shows the end result")));
}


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
let live = null; // the live preview: { saved, at (the picture's rect), drop }
let outlines = null;
const inside = (r, x, y) => x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;

/** Where a drop at `x`, `y` would put `moving`: the marker under the pointer, if any. */
export function protoDropAt(x, y, moving) {
  // A live preview holds while the pointer stays on its picture: the Layout under it has changed.
  if (live && inside(live.at, x, y)) return live.drop;
  if (live) { protoRestore(live.saved); live = null; }
  const d = markerDrop(x, y, moving);
  showOutlines(null);
  if (!d) return null;
  if (V.preview === "outlines") {
    showOutlines(protoPreview(moving, d.target, d.zone));
    return { ...d, hideZone: true };
  }
  if (V.preview === "live" && moving) {
    const at = markers.querySelector(".p29-marker.on").getBoundingClientRect();
    const saved = protoSave();
    protoApply(moving, d.target, d.zone);
    live = { saved, at, drop: { ...d, hideZone: true } };
    return live.drop;
  }
  return d;
}
function showOutlines(list) {
  if (!list) { outlines?.remove(); outlines = null; return; }
  if (!outlines) { outlines = h("div", { class: "p29-outlines" }); document.body.append(outlines); }
  outlines.replaceChildren(...list.map((o) => h("div", { class: "p29-out" + (o.moved ? " moved" : ""), style: `left:${o.rect.left}px;top:${o.rect.top}px;width:${o.rect.width}px;height:${o.rect.height}px` },
    h("span", {}, o.label + (o.tabs ? `  · ${o.tabs} tabs` : "")))));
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

/** The drag ended: a live preview goes back first, so the drop then happens as usual. */
export function protoDragEnd() {
  if (live) { protoRestore(live.saved); live = null; }
  showOutlines(null);
  markers?.remove();
  markers = null;
}
