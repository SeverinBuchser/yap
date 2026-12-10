// Actions (ADR 0017): buttons Plugins add to the top bar of other kinds of Card, declared in their
// plugin.json. yap draws them with its own icons; using one opens the Plugin's Card with an input
// filled in from the Card the button is on, or, for an Action that reuses, gives that input to the
// Plugin's Card that's open.

import { h, base } from "./dom.js";
import { HISTORY, TERMINAL, SETTINGS, PLUGIN, ACTIONS, search } from "./icons.js";
import { inGit, badgeText } from "./workspace.js";
import { openActionFan } from "./splitmenu.js";

/** The icons an Action may name. One yap doesn't know shows as a Plugin's. */
const ICONS = { history: HISTORY, terminal: TERMINAL, settings: SETTINGS, plugin: PLUGIN, search: search() };

/** Each Plugin's Actions, `[{ plugin, action }]`, as the core last listed them. */
let known = [];

/** What a Card of each kind fills into an Action's slots, and whether each `when` holds of it. */
const KINDS = {
  viewer: {
    slots: (card) => ({ root: card.file.root, path: card.file.path, name: base(card.file.path), badges: badgeText(card.file.root) }),
    holds: { git: (card) => inGit(card.file.root) },
  },
};

/** Takes the Plugins the core listed, `[{ name, actions }]`. Returns whether their Actions changed. */
export function setActions(plugins) {
  const now = plugins.flatMap((p) => (p.actions ?? []).map((action) => ({ plugin: p.name, action })));
  const changed = JSON.stringify(now) !== JSON.stringify(known);
  known = now;
  return changed;
}

/** `value` with every `{slot}` in its strings filled in from `slots`. */
function fill(value, slots) {
  if (typeof value === "string") return value.replace(/\{([a-z]+)\}/g, (all, slot) => slots[slot] ?? all);
  if (Array.isArray(value)) return value.map((v) => fill(v, slots));
  if (value && typeof value === "object") return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, fill(v, slots)]));
  return value;
}

/** The Actions for `card`'s top bar, `""` when there are none. `use(plugin, input, reuse)` does
 *  what one asks. They're buttons while the Card has room; on a narrow Card, two or more fold into
 *  one button that fans them out (style.css). */
export function actionButtons(card, use) {
  const kind = KINDS[card.kind];
  if (!kind) return "";
  const items = known
    .filter(({ action }) => action.on === card.kind && (action.when ?? []).every((w) => kind.holds[w]?.(card)))
    .map(({ plugin, action }) => ({
      html: ICONS[action.icon] ?? PLUGIN,
      label: fill(action.title, kind.slots(card)),
      // Filled in when used: the Workspace may have changed since the bar was drawn.
      onPick: () => use(plugin, fill(action.input ?? null, kind.slots(card)), !!action.reuse),
    }));
  if (!items.length) return "";
  const buttons = items.map((i) => h("button", { class: "chip ico act", html: i.html, title: i.label, onclick: i.onPick }));
  const many = items.length > 1;
  const fold = many ? h("button", { class: "chip ico smtrig actrig", html: ACTIONS, title: "Actions" }) : "";
  if (fold) fold.addEventListener("click", (e) => { e.stopPropagation(); openActionFan(fold, items); });
  return h("div", { class: `acts${many ? " many" : ""}` }, buttons, fold);
}
