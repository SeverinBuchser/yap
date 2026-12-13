// Reloading the Workspace's environment in every Terminal (ADR 0019), and what it says: a toast
// when every Terminal reloaded, else a notice naming those that wait for their next prompt or can't
// be reached, which updates as they reload and goes once none waits. One naming only Terminals that
// can't be reached stays until you dismiss it: nothing would change it.

import { h, notice, toast } from "./dom.js";
import { reloadEnvironment as reload } from "./backend.js";

/** The notice of the last reload, while it's shown: its element, and the Terminals it names,
 *  `[{ terminal, state, name }]`. */
let shown = null;

/** Reloads the environment in every Terminal of the window, and says how it went. `terminal(id)` is
 *  the Terminal with that id, if it's open. */
export async function reloadEnvironment(terminal) {
  let reloaded;
  try {
    reloaded = await reload();
  } catch (e) {
    notice(`Can't reload the environment: ${e}`);
    return;
  }
  shown?.el.remove();
  shown = null;
  // A Terminal may have reloaded, or closed, before the answer came.
  const stillWaits = (r) => !!terminal(r.terminal)?.overview.reload_waits;
  const left = reloaded.filter((r) => r.state === "unreachable" || (r.state === "waits" && stillWaits(r)));
  if (!left.length) {
    toast(reloaded.length ? `Reloaded the environment in ${terminals(reloaded.length)}` : "No Terminal is open to reload");
    return;
  }
  const text = h("span");
  const el = h("div", { class: "notice" }, text, h("button", { title: "Dismiss", onclick: () => { el.remove(); if (shown?.el === el) shown = null; } }, "✕"));
  shown = { el, text, all: reloaded.length, left, waited: left.some((r) => r.state === "waits") };
  paint();
  document.getElementById("notices").append(el);
}

/** Tells the notice that Terminal `card` changed: once its shell loaded the environment, it no
 *  longer waits. */
export function reloadChanged(card) {
  if (!shown || card.overview.reload_waits) return;
  const at = shown.left.findIndex((r) => r.terminal === card.id && r.state === "waits");
  if (at < 0) return;
  shown.left.splice(at, 1);
  paint();
}

/** Tells the notice that Terminal `id` closed: it's no longer named, nor counted. */
export function reloadClosed(id) {
  const at = shown?.left.findIndex((r) => r.terminal === id) ?? -1;
  if (at < 0) return;
  shown.left.splice(at, 1);
  shown.all -= 1;
  paint();
}

/** "1 Terminal", "4 Terminals". */
const terminals = (n) => `${n} Terminal${n === 1 ? "" : "s"}`;

/** Says what the shown notice is about, and takes it away once no Terminal waits. */
function paint() {
  const { el, text, all, left, waited } = shown;
  const waits = left.filter((r) => r.state === "waits");
  const unreachable = left.filter((r) => r.state === "unreachable");
  if ((waited && !waits.length) || !left.length) {
    el.remove();
    shown = null;
    return;
  }
  const said = [`Reloaded the environment in ${all - left.length} of ${terminals(all)}.`];
  for (const r of waits) said.push(`Terminal ${r.terminal} (${r.name}) reloads at its next prompt.`);
  for (const r of unreachable) said.push(`Terminal ${r.terminal} (${r.name}) has no shell integration.`);
  text.textContent = said.join(" ");
}
