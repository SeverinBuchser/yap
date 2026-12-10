// PROTOTYPE (#29), throwaway: dropping a dragged Card on markers. While dragging, five markers
// (the split button's pictures) sit on the Card under the pointer: its four sides and a tab. Four
// more at the window's edges put it beside everything. Only a drop on a marker counts. Beside a
// Card in a folded Split, a drop targets the outermost folded Split. Every Card then glides to
// where the drop put it. Lives on the branch prototype/29-drop-designs only.

import { h } from "./dom.js";
import { L, find, parentOf, leaves, wouldFit } from "./layout.js";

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
/** Where a drop at `x`, `y` would put `moving`: the marker under the pointer, if any. */
export function protoDropAt(x, y, moving) {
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
  markers?.remove();
  markers = null;
}

// ---------- the drop, animated ----------
// Every Card glides from where it was to where the drop put it (FLIP: measure, change, invert,
// play). The dropped Card glides from its old place (or from the pointer, if it was a hidden tab)
// and flashes the highlight colour as it lands.

const FLIP_MS = 320, SPRING = "cubic-bezier(.2,.9,.25,1.08)";

/** Where every Card is on screen now. */
export function protoSnapshot() {
  const at = new Map();
  for (const l of leaves(L.root)) at.set(l.card.el, l.card.el.getBoundingClientRect());
  return at;
}
/** Plays the move from `before` to now; `moved` is the dropped Card's node, `up` the mouseup. */
export function protoFlip(before, moved, up) {
  for (const l of leaves(L.root)) {
    const el = l.card.el, to = el.getBoundingClientRect();
    if (!to.width || !to.height) continue; // a hidden tab
    let from = before.get(el);
    const isMoved = l === moved;
    if (!from || !from.width || !from.height) {
      if (!isMoved) continue;
      from = { left: up.clientX - 60, top: up.clientY - 40, width: 120, height: 80 };
    }
    const dx = from.left - to.left, dy = from.top - to.top, sx = from.width / to.width, sy = from.height / to.height;
    if (Math.abs(dx) < 1 && Math.abs(dy) < 1 && Math.abs(sx - 1) < 0.01 && Math.abs(sy - 1) < 0.01) continue;
    el.style.transformOrigin = "0 0";
    if (isMoved) el.style.zIndex = "50";
    const anim = el.animate([
      { transform: `translate(${dx}px, ${dy}px) scale(${sx}, ${sy})` },
      { transform: "none" },
    ], { duration: FLIP_MS, easing: SPRING });
    anim.onfinish = anim.oncancel = () => { el.style.transformOrigin = ""; el.style.zIndex = ""; };
  }
  moved.card.el.animate([
    { boxShadow: "0 0 0 2px var(--yap-highlight), 0 0 24px color-mix(in srgb, var(--yap-highlight) 50%, transparent)" },
    { boxShadow: "0 0 0 2px var(--yap-highlight), 0 0 24px color-mix(in srgb, var(--yap-highlight) 50%, transparent)", offset: 0.6 },
    { boxShadow: "0 0 0 0 transparent" },
  ], { duration: FLIP_MS + 500, easing: "ease-out" });
}
