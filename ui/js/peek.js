// The Peek: a small preview of a file, shown when you hover its path in the terminal. Click the
// path to pin it; Space or ⤢ opens it as a Viewer.

import { h, base } from "./dom.js";
import { readFile } from "./backend.js";
import { kindOf, icon, modesFor, defaultMode, visualView, codeView, diffView } from "./render.js";
import { lookAt } from "./viewer.js";
import { nodeOfCard } from "./layout.js";
import { badgeEls, fileName } from "./workspace.js";
import { viewSwitch } from "./icons.js";

/** The Peek: its element, its file, whether it's pinned, and the Terminal it peeks from, the
 *  Opener of the Viewer it opens as (ADR 0018). */
const P = { el: null, file: null, from: null, pinned: false, timer: 0, hide: 0, urls: [] };
/** How long the mouse rests on a path before the Peek shows, so passing over paths doesn't flash
 *  previews. */
const SHOW_DELAY = 350;
/** How long the Peek stays after the mouse leaves, so it can move onto the Peek. */
const HIDE_DELAY = 300;

export const peekShown = () => !!P.el;

/** Shows the Peek of `file` near the mouse after a moment, from Terminal `terminal`. */
export function peekSoon(file, event, terminal = null) {
  clearTimeout(P.hide);
  clearTimeout(P.timer);
  const at = { x: event.clientX, y: event.clientY };
  P.timer = setTimeout(() => showPeek(file, at, false, terminal), SHOW_DELAY);
}

/** Hides the Peek soon, unless it's pinned or the mouse moves onto it. */
export function peekLeave() {
  clearTimeout(P.timer);
  if (!P.pinned) P.hide = setTimeout(hidePeek, HIDE_DELAY);
}

export function hidePeek() {
  clearTimeout(P.timer);
  P.el?.remove();
  P.urls.forEach((u) => URL.revokeObjectURL(u));
  Object.assign(P, { el: null, file: null, from: null, pinned: false, urls: [] });
}

/** Opens the Peek's file only to look at it, growing from the Peek. */
export function expandPeek() {
  if (!P.el) return;
  const rect = P.el.getBoundingClientRect(), file = P.file, terminal = P.from;
  hidePeek();
  lookAt(file, { from: rect, opener: terminal && nodeOfCard(terminal) });
}

/** Shows the Peek of `file` at `at` (`{ x, y }`), pinned or not, from Terminal `terminal`. */
export async function showPeek(file, at, pin, terminal = null) {
  if (P.el && P.file.root === file.root && P.file.path === file.path) {
    if (pin) { P.pinned = true; P.el.classList.add("pinned"); P.el.querySelector(".pin").textContent = "pinned · Esc closes"; }
    return;
  }
  hidePeek();
  const W = Math.min(520, innerWidth - 16), H = Math.min(340, innerHeight * 0.55);
  const below = at.y + 16 + H < innerHeight;
  const bar = h("div", { class: "toolbar" }, icon(kindOf(file.path)), h("b", { title: fileName(file) }, base(file.path)), badgeEls(file.root));
  const body = h("div", { class: "grow" }, h("div", { class: "none" }, "Loading…"));
  const card = h("div", { class: "peek" + (pin ? " pinned" : ""), style: `left:${Math.max(8, Math.min(at.x - 20, innerWidth - W - 8))}px; top:${below ? at.y + 14 : Math.max(8, at.y - H - 14)}px` },
    bar, body,
    h("div", { class: "foot" }, h("span", { class: "pin" }, pin ? "pinned · Esc closes" : "click the path to pin"), h("div", { class: "spacer" }), h("span", { class: "kbd" }, "Space"), h("span", { class: "pin" }, "open as a Card")));
  card.addEventListener("mouseenter", () => clearTimeout(P.hide));
  card.addEventListener("mouseleave", () => { if (!P.pinned) P.hide = setTimeout(hidePeek, HIDE_DELAY); });
  Object.assign(P, { el: card, file, from: terminal, pinned: pin });
  document.body.append(card);
  let data;
  try {
    data = await readFile(file.root, file.path);
  } catch (e) {
    body.replaceChildren(h("div", { class: "none" }, String(e)));
    return;
  }
  if (P.el !== card) return;
  let mode = defaultMode(data);
  const paint = () => {
    P.urls.forEach((u) => URL.revokeObjectURL(u));
    P.urls = [];
    const modes = modesFor(data);
    bar.replaceChildren(icon(kindOf(file.path)), h("b", { title: fileName(file) }, base(file.path)), badgeEls(file.root), h("div", { class: "spacer" }),
      modes.length > 1 ? viewSwitch(modes, mode, (k) => { mode = k; paint(); }) : "",
      h("button", { class: "chip", title: "Open as a Card (Space)", onclick: expandPeek }, "⤢"));
    body.replaceChildren(mode === "visual" ? visualView(data, P.urls) : mode === "diff" ? diffView(data) : codeView(data));
  };
  paint();
}
