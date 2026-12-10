// The line icons yap draws itself, and the view switch that shows them when a Card is narrow.

import { h } from "./dom.js";

const svg = (body, size = 14) => `<svg width="${size}" height="${size}" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">${body}</svg>`;

/** A Terminal. */
export const TERMINAL = svg('<rect x="1.5" y="2" width="11" height="10" rx="1.5"/><path d="M4 5.5l2 1.5-2 1.5M7.5 9h2.5"/>');
/** The History: a branch. */
export const HISTORY = svg('<circle cx="4" cy="3" r="1.6"/><circle cx="4" cy="11" r="1.6"/><circle cx="10.5" cy="4.5" r="1.6"/><path d="M4 4.6v4.8M10.5 6.1c0 2.6-6.5 1.6-6.5 3.3"/>');
/** The Settings: two sliders. */
export const SETTINGS = svg('<path d="M2 4h10M2 10h10"/><circle cx="5" cy="4" r="1.6" fill="var(--yap-background)"/><circle cx="9" cy="10" r="1.6" fill="var(--yap-background)"/>');
/** The Actions folded into one button on a narrow Card: three dots. */
export const ACTIONS = svg('<circle cx="3" cy="7" r="1.1" fill="currentColor"/><circle cx="7" cy="7" r="1.1" fill="currentColor"/><circle cx="11" cy="7" r="1.1" fill="currentColor"/>');
/** A Plugin: a box. */
export const PLUGIN = svg('<path d="M7 1.5l5 2.5v6l-5 2.5-5-2.5V4z"/><path d="M2 4l5 2.5L12 4M7 6.5v6"/>');
/** The split button: a Card with a new one beside it. */
export const SPLIT = svg('<rect x="1.5" y="2" width="11" height="10" rx="2"/><path d="M7 2v10"/><path d="M9.75 5.6v2.8M8.35 7h2.8"/>');
/** The chevron on a row that opens, pointing right; turned down while it's open. The Docker Plugin
 *  draws the same one. */
export const CHEVRON = svg('<path d="M5.5 3.5L9 7l-3.5 3.5"/>', 12);
/** A Search, at `size` px. */
export const search = (size = 14) => `<svg width="${size}" height="${size}" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><circle cx="7" cy="7" r="4.6"/><path d="M10.4 10.4l3.6 3.6"/></svg>`;

/** An icon element for one of the icons above. */
export const iconOf = (markup) => h("span", { class: "gico", html: markup });

/** The icon of each view a view switch offers, shown instead of its name on a narrow Card. */
const VIEW_ICON = {
  Preview: '<path d="M1.5 7s2-4 5.5-4 5.5 4 5.5 4-2 4-5.5 4-5.5-4-5.5-4z"/><circle cx="7" cy="7" r="1.8"/>',
  Picture: '<rect x="1.5" y="2.5" width="11" height="9" rx="1.5"/><path d="M1.5 10l3.2-3.2 2.6 2.6 1.8-1.8 3.4 3.4"/><circle cx="9.6" cy="5.4" r="1"/>',
  Page: '<rect x="1.5" y="2.5" width="11" height="9" rx="1.5"/><path d="M1.5 5h11"/>',
  Tree: '<path d="M3 2.5v9M3 5h4M3 9.5h4"/><circle cx="9" cy="5" r="1.4"/><circle cx="9" cy="9.5" r="1.4"/>',
  Source: '<path d="M5 4L2 7l3 3M9 4l3 3-3 3"/>',
  Changes: '<path d="M7 2.5v5M4.5 5h5M4.5 11h5"/>',
  Commits: '<path d="M4 1.5v11"/><circle cx="4" cy="4" r="1.5" fill="currentColor"/><circle cx="4" cy="10" r="1.5" fill="currentColor"/><path d="M7.5 4h5M7.5 10h5"/>',
  Both: '<rect x="1.5" y="2.5" width="11" height="9" rx="1.5"/><path d="M6 2.5v9"/>',
};

/** A view switch: one pill per `[key, label]` in `views`, `current` on. Each shows its name while
 *  the Card has room, its icon when it's narrow (style.css). */
export function viewSwitch(views, current, onPick) {
  return h("div", { class: "seg" }, views.map(([key, label]) => h("button", { class: key === current ? "on" : "", title: label, onclick: () => onPick(key) },
    VIEW_ICON[label] ? h("span", { class: "si", html: svg(VIEW_ICON[label]) }) : "", h("span", { class: "sl" }, label))));
}
