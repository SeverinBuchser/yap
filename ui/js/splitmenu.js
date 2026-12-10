// The split button in each Card's top bar. It fans out three pictures: split right, split down,
// and add to the Stack. Picking one adds a Search there, which turns into what you pick in it.
// The Actions that don't fit a narrow Card's top bar fan out the same way (ADR 0017); one fan is
// out at a time.

import { h } from "./dom.js";
import { SPLIT } from "./icons.js";
import { keys } from "./keys.js";
import { picture, fanPreview, fanPreviewEnd } from "./drop.js";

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
/** How long the outlines stay after the pointer leaves a choice, so moving to the next one morphs
 *  them rather than fading them out and in. */
const LINGER_MS = 150;
/** How long the fan takes to fan out, as in style.css: `fanout` and the last choice's delay. Its
 *  choices can't be picked or hovered before, while they're still flying. */
const OPEN_MS = 420 + (CHOICES.length - 1) * 40;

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

/** Fans out the choices for `card` from `button`. Hovering one outlines where every Card will be. */
function openFan(button, pick, card) {
  closeFan(true);
  const r = button.getBoundingClientRect();
  // A choice hovered while it's still flying shows its outlines once it lands, at the next move.
  // Leaving a choice keeps its outlines a moment: the next choice's outlines glide out of them.
  let previewing = null, linger = 0;
  const ready = () => el.classList.contains("ready");
  // The fan sits on the button's centre; its pictures spring out in an arc clear of the top bar.
  const el = h("div", { class: "smenu s-fan opening", style: `left:${r.left + r.width / 2}px; top:${r.top + r.height / 2}px` },
    CHOICES.map((c, i) => h("button", { class: "smi", style: `--i:${i}`,
      onclick: () => { if (!ready()) return; closeFan(true); pick(c.zone); },
      onmousemove: () => {
        if (!ready()) return;
        clearTimeout(linger);
        if (previewing !== c.zone) { previewing = c.zone; fanPreview(card, c.zone); }
      },
      onmouseleave: () => {
        clearTimeout(linger);
        linger = setTimeout(() => { previewing = null; fanPreviewEnd(); }, LINGER_MS);
      } }, picture(c.zone), h("span", { class: "sml" }, c.label))));
  document.body.append(el);
  button.classList.add("on");
  open = { el, button, stopLinger: () => clearTimeout(linger) };
  // Each picture plays once as it lands; after that, hovering plays it.
  requestAnimationFrame(() => requestAnimationFrame(() => el.classList.add("play")));
  setTimeout(() => el.classList.add("ready"), OPEN_MS);
  setTimeout(() => el.classList.remove("play", "opening"), PLAY_MS);
}

/** The fan of Actions: how far apart its buttons are along the arc, and the widest it spreads. */
const ACTION_GAP = 40;
const ACTION_SPREAD = 60;

/** Fans out `items`, `[{ html, label, onPick }]`, from `button`, in an arc from below it to its lower
 *  left, as the split button's pictures, wider the more there are. */
export function openActionFan(button, items) {
  if (open?.button === button) { closeFan(); return; }
  closeFan(true);
  const r = button.getBoundingClientRect();
  const n = items.length;
  const step = n > 1 ? Math.min(30, ACTION_SPREAD / (n - 1)) : 0;
  const rad = n > 1 ? Math.max(72, Math.ceil(ACTION_GAP / (step * Math.PI / 180))) : 72;
  const opening = 420 + (n - 1) * 40;
  const ready = () => el.classList.contains("ready");
  const el = h("div", { class: "smenu a-fan opening", style: `left:${r.left + r.width / 2}px; top:${r.top + r.height / 2}px; --rad:${rad}px; --n:${n}` },
    items.map((item, i) => h("button", { class: "afi", style: `--i:${i}; --a:${90 + (n - 1 - i) * step}deg`,
      onclick: () => { if (!ready()) return; closeFan(true); item.onPick(); } },
      h("span", { class: "afb", html: item.html }), h("span", { class: "sml" }, item.label))));
  document.body.append(el);
  button.classList.add("on");
  open = { el, button, stopLinger: () => {} };
  setTimeout(() => el.classList.add("ready"), opening);
  setTimeout(() => el.classList.remove("opening"), opening);
}

/** Folds the fan back in (at once with `now`). */
export function closeFan(now = false) {
  if (!open) return;
  const { el, button, stopLinger } = open;
  open = null;
  stopLinger();
  fanPreviewEnd();
  button.classList.remove("on");
  if (now) { el.remove(); return; }
  el.classList.add("closing");
  setTimeout(() => el.remove(), CLOSE_MS);
}

/** Whether the fan is out. */
export const fanOpen = () => open !== null;

addEventListener("mousedown", (e) => { if (open && !e.target.closest?.(".smenu, .smtrig")) closeFan(); }, true);
