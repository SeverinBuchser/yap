// The split button in each Card's top bar. It fans out three pictures: split right, split down,
// and add to the Stack. Picking one adds a Search there, which turns into what you pick in it.

import { h } from "./dom.js";
import { SPLIT } from "./icons.js";
import { keys } from "./keys.js";
import { protoFanPreview, protoFanPreviewEnd } from "./prototype-drop.js"; // PROTOTYPE (#29)

/** The choices, in the order they fan out. */
const CHOICES = [
  { zone: "right", label: `Split right  ${keys("⌘D")}` },
  { zone: "bottom", label: `Split down  ${keys("⇧⌘D")}` },
  { zone: "center", label: "Add to Stack" },
];
/** How long the fan takes to fold back in, as in style.css (`fanin`). */
const CLOSE_MS = 170;
/** How long the pictures play once after the fan opens, as in style.css. */
const PLAY_MS = 1500;

let open = null;

/** The split button for `card`. `onPick(card, zone)` runs with the choice. */
export function splitButton(card, onPick) {
  const button = h("button", { class: "chip ico smtrig", title: "Split or stack: open something beside, below, or as a tab", html: SPLIT });
  button.addEventListener("click", (e) => {
    e.stopPropagation();
    if (open?.button === button) closeFan();
    else openFan(button, (zone) => onPick(card, zone), card);
  });
  return h("div", { class: "splits" }, button);
}

/** A little picture of what a choice does: the Card, and a pink one arriving beside, below, or as
 *  a tab. */
const picture = (zone) => h("span", { class: `pic z-${zone}` }, h("i", { class: "old" }), h("i", { class: "new" }), h("i", { class: "tabs" }, h("b"), h("b")));

function openFan(button, pick, card) {
  closeFan(true);
  const r = button.getBoundingClientRect();
  // The fan sits on the button's centre; its pictures spring out in an arc clear of the top bar.
  const el = h("div", { class: "smenu s-fan opening", style: `left:${r.left + r.width / 2}px; top:${r.top + r.height / 2}px` },
    CHOICES.map((c, i) => h("button", { class: "smi", style: `--i:${i}`, onclick: () => { closeFan(true); pick(c.zone); },
      // PROTOTYPE (#29): hovering a choice outlines where every Card will be.
      onmouseenter: () => protoFanPreview(card, c.zone), onmouseleave: protoFanPreviewEnd }, picture(c.zone), h("span", { class: "sml" }, c.label))));
  document.body.append(el);
  button.classList.add("on");
  open = { el, button };
  // Each picture plays once as it lands; after that, hovering plays it.
  requestAnimationFrame(() => requestAnimationFrame(() => el.classList.add("play")));
  setTimeout(() => el.classList.remove("play", "opening"), PLAY_MS);
}

/** Folds the fan back in (at once with `now`). */
export function closeFan(now = false) {
  if (!open) return;
  const { el, button } = open;
  open = null;
  protoFanPreviewEnd(); // PROTOTYPE (#29)
  button.classList.remove("on");
  if (now) { el.remove(); return; }
  el.classList.add("closing");
  setTimeout(() => el.remove(), CLOSE_MS);
}

/** Whether the fan is out. */
export const fanOpen = () => open !== null;

addEventListener("mousedown", (e) => { if (open && !e.target.closest?.(".smenu, .smtrig")) closeFan(); }, true);
