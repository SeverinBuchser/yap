// Self-update's notice at the foot of the window (ADR 0010): the core says where it stands, this
// shows it with the button for the next step, and asks before a restart that would stop work.

import { h } from "./dom.js";
import { installUpdate, restartUpdate, restartAnyway } from "./backend.js";

/** The one notice about an update, or null. */
let shown = null;
/** The question restarting asked, or null. */
let question = null;

/** Replaces `el` with `next` in the notices, or removes it when `next` is null. */
function swap(el, next) {
  el?.remove();
  if (next) document.getElementById("notices").append(next);
  return next;
}

/** A notice with `text`, buttons and a dismiss button. */
function box(text, ...buttons) {
  const el = h("div", { class: "notice" }, h("span", {}, text), ...buttons, h("button", { title: "Dismiss", onclick: () => el.remove() }, "✕"));
  return el;
}

const action = (label, onclick) => h("button", { class: "action", onclick }, label);

/** Shows where self-update stands: `{ state, version, message }`, state being "none", "available",
 *  "installing", "installed" or "failed". */
export function showUpdate({ state, version, message }) {
  if (state === "none") shown = swap(shown, null);
  else if (state === "available") shown = swap(shown, box(`yap ${version} is available`, action("Install", () => installUpdate())));
  else if (state === "installing") shown = swap(shown, box(`Installing yap ${version}…`));
  else if (state === "installed") shown = swap(shown, box(`yap ${version} is installed`, action("Restart", () => restartUpdate())));
  else shown = swap(shown, box(`Can't update yap: ${message}`));
}

/** Asks whether to restart although `text` would stop. */
export function confirmRestart(text) {
  const cancel = action("Cancel", () => (question = swap(question, null)));
  const restart = action("Restart anyway", () => restartAnyway());
  question = swap(question, box(`${text} Restart anyway?`, restart, cancel));
}
