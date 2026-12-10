// PROTOTYPE (#29), throwaway: three ways a dragged Card picks where it drops, switched from a
// floating bar at the bottom of the window. Lives on the branch prototype/29-drop-designs only.
//
//   A  Zones:   today's zones, with a bigger middle (tab) and labels that name the target.
//   B  Top bar: dropping on a Card's top bar or a Stack's tabs makes a tab; the body only splits.
//   C  Markers: a compass of five markers on the Card under the pointer, plus four at the window's
//               edges; only a drop on a marker counts.
//
// The bar also switches what a drop beside a Card in a folded Split targets: the outermost folded
// Split (today) or the Card under the pointer.

import { h } from "./dom.js";
import { L, find, parentOf, leaves, wouldFit } from "./layout.js";

const VARIANTS = { A: "Zones", B: "Top bar makes a tab", C: "Markers" };
export const P = {
  variant: localStorage.getItem("proto29.variant") || "A",
  folded: localStorage.getItem("proto29.folded") || "outer",
};
const EDGE_ZONE = 26;

// ---------- the switcher ----------
export function mountSwitcher() {
  const keys = Object.keys(VARIANTS);
  const label = h("span", { class: "p29-label" });
  const fold = h("button", { class: "p29-fold" });
  const paint = () => {
    label.textContent = `${P.variant} · ${VARIANTS[P.variant]}`;
    fold.textContent = P.folded === "outer" ? "folded: outermost Split" : "folded: Card under pointer";
  };
  const step = (d) => {
    P.variant = keys[(keys.indexOf(P.variant) + d + keys.length) % keys.length];
    localStorage.setItem("proto29.variant", P.variant);
    paint();
  };
  fold.onclick = () => {
    P.folded = P.folded === "outer" ? "card" : "outer";
    localStorage.setItem("proto29.folded", P.folded);
    paint();
  };
  paint();
  document.body.append(h("div", { class: "p29-bar" },
    h("button", { onclick: () => step(-1), title: "Previous design" }, "‹"), label,
    h("button", { onclick: () => step(1), title: "Next design" }, "›"), fold));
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
 *  outermost folded Split when the bar says so. */
function targetOf(n, zone) {
  const parent = parentOf(n.id), own = parent?.type === "stack" ? parent : n;
  if (zone === "center" || P.folded === "card") return own;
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
function edgeDrop(x, y, moving) {
  const st = document.getElementById("tree").getBoundingClientRect();
  const edge = [["left", x - st.left], ["right", st.right - x], ["top", y - st.top], ["bottom", st.bottom - y]]
    .filter(([, d]) => d < EDGE_ZONE).sort((a, b) => a[1] - b[1])[0];
  if (!edge || (moving && L.root.id === moving.id)) return null;
  return drop(L.root, edge[0], moving, { whole: true });
}
const nearestSide = (rx, ry) => [["left", rx], ["right", 1 - rx], ["top", ry], ["bottom", 1 - ry]].sort((a, b) => a[1] - b[1])[0][0];

// ---------- A: zones ----------
function dropA(x, y, moving) {
  const e = edgeDrop(x, y, moving);
  if (e) return e;
  const c = cardAt(x, y);
  if (!c || c.n === moving) return null;
  const r = c.el.getBoundingClientRect(), rx = (x - r.left) / r.width, ry = (y - r.top) / r.height;
  const zone = rx > 0.2 && rx < 0.8 && ry > 0.2 && ry < 0.8 ? "center" : nearestSide(rx, ry);
  return drop(targetOf(c.n, zone), zone, moving);
}

// ---------- B: top bar or tabs make a tab ----------
function dropB(x, y, moving) {
  const e = edgeDrop(x, y, moving);
  if (e) return e;
  const hit = document.elementFromPoint(x, y);
  const tabs = hit?.closest("#tree .tabs");
  if (tabs) {
    const n = find(tabs.dataset.n);
    if (n) return drop(n, "center", moving);
  }
  const c = cardAt(x, y);
  if (!c || c.n === moving) return null;
  if (hit.closest(".card > .head")) return drop(targetOf(c.n, "center"), "center", moving);
  const head = c.el.querySelector(":scope > .head")?.getBoundingClientRect();
  const r = c.el.getBoundingClientRect(), top = head ? head.bottom : r.top;
  const rx = (x - r.left) / r.width, ry = (y - top) / (r.bottom - top);
  const zone = nearestSide(rx, ry);
  return drop(targetOf(c.n, zone), zone, moving);
}

// ---------- C: markers ----------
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
function dropC(x, y, moving) {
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

/** Where a drop at `x`, `y` would put `moving`, by the design the bar picked. */
export function protoDropAt(x, y, moving) {
  return P.variant === "B" ? dropB(x, y, moving) : P.variant === "C" ? dropC(x, y, moving) : dropA(x, y, moving);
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
