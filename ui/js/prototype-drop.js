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

// ---------- the drop, animated: variants, switched from a bar at the bottom ----------
//   1 Glide:  every Card glides and stretches from where it was to where it is now.
//   2 Slide:  every Card slides (no stretching) and fades in at its new size.
//   3 Trace:  the Layout changes at once; a pink outline flies from the dropped Card's old place
//             to its new one, and outlines show where the other Cards went.
//   4 Land:   the Layout changes at once; the dropped Card springs in from the pointer.
// The dropped Card flashes the highlight colour as it lands in all of them.

const ANIMS = { glide: "Glide", slide: "Slide", trace: "Trace", land: "Land" };
const A = { anim: localStorage.getItem("proto29.anim") || "glide", slow: localStorage.getItem("proto29.slow") === "1" };
const ms = (n) => (A.slow ? n * 3 : n);
const SPRING = "cubic-bezier(.2,.9,.25,1.08)", POP = "cubic-bezier(.34,1.56,.64,1)";

export function mountSwitcher() {
  const keys = Object.keys(ANIMS), label = h("span", { class: "p29-label" }), slow = h("button", { class: "p29-fold" });
  const paint = () => { label.textContent = `${keys.indexOf(A.anim) + 1} · ${ANIMS[A.anim]}`; slow.textContent = A.slow ? "slow ×3" : "normal speed"; };
  const step = (d) => { A.anim = keys[(keys.indexOf(A.anim) + d + keys.length) % keys.length]; localStorage.setItem("proto29.anim", A.anim); paint(); };
  slow.onclick = () => { A.slow = !A.slow; localStorage.setItem("proto29.slow", A.slow ? "1" : "0"); paint(); };
  paint();
  document.body.append(h("div", { class: "p29-bar" },
    h("button", { onclick: () => step(-1), title: "Previous animation" }, "‹"), label,
    h("button", { onclick: () => step(1), title: "Next animation" }, "›"), slow));
}

/** Where every Card is on screen now. */
export function protoSnapshot() {
  const at = new Map();
  for (const l of leaves(L.root)) at.set(l.card.el, l.card.el.getBoundingClientRect());
  return at;
}
const shown = (r) => r && r.width > 0 && r.height > 0;
const same = (a, b) => Math.abs(a.left - b.left) < 1 && Math.abs(a.top - b.top) < 1 && Math.abs(a.width - b.width) < 1 && Math.abs(a.height - b.height) < 1;
const fromPointer = (up) => ({ left: up.clientX - 60, top: up.clientY - 40, width: 120, height: 80 });

/** Plays the move from `before` to now; `moved` is the dropped Card's node, `up` the mouseup. */
export function protoFlip(before, moved, up) {
  const moves = [];
  for (const l of leaves(L.root)) {
    const el = l.card.el, to = el.getBoundingClientRect(), isMoved = l === moved;
    if (!shown(to)) continue;
    let from = before.get(el);
    if (!shown(from)) { if (!isMoved) continue; from = fromPointer(up); }
    if (!isMoved && same(from, to)) continue;
    moves.push({ el, from, to, isMoved });
  }
  ({ glide, slide, trace, land })[A.anim](moves, moved, up);
  flash(moved.card.el);
}
function flash(el) {
  const ring = "0 0 0 2px var(--yap-highlight), 0 0 24px color-mix(in srgb, var(--yap-highlight) 50%, transparent)";
  el.animate([{ boxShadow: ring }, { boxShadow: ring, offset: 0.6 }, { boxShadow: "0 0 0 0 transparent" }], { duration: ms(820), easing: "ease-out" });
}
function lift(el, isMoved, anim) {
  el.style.transformOrigin = "0 0";
  if (isMoved) { el.style.position = "relative"; el.style.zIndex = "50"; }
  anim.onfinish = anim.oncancel = () => { el.style.transformOrigin = ""; el.style.zIndex = ""; el.style.position = ""; };
}
function glide(moves) {
  for (const { el, from, to, isMoved } of moves) {
    const t = `translate(${from.left - to.left}px, ${from.top - to.top}px) scale(${from.width / to.width}, ${from.height / to.height})`;
    lift(el, isMoved, el.animate([{ transform: t }, { transform: "none" }], { duration: ms(320), easing: SPRING }));
  }
}
function slide(moves) {
  for (const { el, from, to, isMoved } of moves) {
    // Centre to centre, no stretching; a resized Card fades up at its new size.
    const dx = from.left + from.width / 2 - (to.left + to.width / 2), dy = from.top + from.height / 2 - (to.top + to.height / 2);
    const resized = Math.abs(from.width - to.width) > 1 || Math.abs(from.height - to.height) > 1;
    lift(el, isMoved, el.animate([
      { transform: `translate(${dx}px, ${dy}px)`, opacity: resized ? 0.35 : 1 },
      { transform: "none", opacity: 1 },
    ], { duration: ms(340), easing: SPRING }));
  }
}
function outline(from, to, strong, delay) {
  const o = h("div", { class: "p29-trace" + (strong ? " strong" : "") });
  document.body.append(o);
  const box = (r) => ({ left: r.left + "px", top: r.top + "px", width: r.width + "px", height: r.height + "px" });
  const a = o.animate([{ ...box(from), opacity: strong ? 1 : 0.8 }, { ...box(to), opacity: 1, offset: 0.75 }, { ...box(to), opacity: 0 }],
    { duration: ms(strong ? 520 : 440), delay: ms(delay), easing: "cubic-bezier(.2,.8,.2,1)", fill: "backwards" });
  a.onfinish = a.oncancel = () => o.remove();
}
function trace(moves) {
  for (const { from, to, isMoved } of moves) if (!isMoved) outline(from, to, false, 0);
  for (const { from, to, isMoved } of moves) if (isMoved) outline(from, to, true, 60);
}
function land(moves, moved, up) {
  const m = moves.find((x) => x.isMoved);
  if (!m) return;
  const { el, to } = m;
  el.style.transformOrigin = `${up.clientX - to.left}px ${up.clientY - to.top}px`;
  const a = el.animate([{ transform: "scale(.2)", opacity: 0 }, { transform: "none", opacity: 1 }], { duration: ms(380), easing: POP });
  a.onfinish = a.oncancel = () => { el.style.transformOrigin = ""; };
}
