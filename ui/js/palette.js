// ⌘P: search the Workspace's files, the History, Terminals and Plugins, from the title bar's search
// button. What you pick opens at its Home, a file in the Loose Viewer (ADR 0018); a file already open
// in a Viewer is shown where it is. After a `>` it lists the Commands instead, and runs the one you
// pick (ADR 0019).

import { h } from "./dom.js";
import { workspaceFiles } from "./backend.js";
import { EVERYWHERE, scopePicker, searchResults, searchIcon, listPlugins, picked } from "./search.js";
import { refreshWorkspace } from "./workspace.js";
import { closePicker } from "./picker.js";
import { commandsFor, runCommand } from "./commands.js";
import { shortcut } from "./keys.js";

/** What, typed first, turns the search into a search of the Commands. */
const COMMAND_MARK = ">";

/** Whether `p`'s search is of the Commands. */
const ofCommands = (p) => p.input.value.startsWith(COMMAND_MARK);

/** The search, while it's open: its elements, and what's in it. */
let P = null;

/** Whether the search is open. */
export const paletteOpen = () => P !== null;

/** Opens the search over the Workspace. `openPicked(what)` opens what was picked: `{ file }`,
 *  `{ view }`, the view being "find" or "terminal", or `{ plugin }`, a Plugin's name (the History's
 *  among them). With `commands`, it opens with `>` typed, listing the Commands that apply to
 *  `card`, the Card that had Focus. */
export async function openPalette(openPicked, { commands = false, card = null } = {}) {
  closePalette();
  const input = h("input", { placeholder: `Open a file, the History, a Plugin… or ${COMMAND_MARK} for a Command` });
  if (commands) input.value = COMMAND_MARK;
  const p = (P = { files: null, plugins: [], sel: 0, all: [], error: null, scope: EVERYWHERE, input, card, res: h("div", { class: "res" }) });
  p.go = (item) => {
    closePalette();
    if (item.run) runCommand(item, p.card);
    else openPicked(picked(item));
  };
  listPlugins().then((plugins) => { p.plugins = plugins; paint(p); });
  const where = scopePicker(p, () => { p.sel = 0; paint(p); }, () => input.focus());
  input.addEventListener("input", () => { p.sel = 0; paint(p); });
  input.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      p.sel = (p.sel + (e.key === "ArrowDown" ? 1 : -1) + p.all.length) % Math.max(1, p.all.length);
      paint(p);
    }
    if (e.key === "Tab" && !e.shiftKey) { e.preventDefault(); if (!ofCommands(p)) where.openMenu(); }
    if (e.key === "Enter" && p.all[p.sel]) p.go(p.all[p.sel]);
    if (e.key === "Escape") { e.stopPropagation(); closePalette(); }
  });
  p.foot = h("span");
  p.where = where;
  p.el = h("div", { id: "palette", class: "palette opening" }, h("label", { class: "qrow" }, searchIcon(17), input, where), p.res, h("div", { class: "foot" }, p.foot));
  p.behind = h("div", { id: "quickcatch", onmousedown: closePalette });
  document.body.append(p.behind, p.el);
  // Drop it from the title bar's search button, lined up with its right edge.
  const r = document.querySelector("#titlebar .barsearch")?.getBoundingClientRect();
  if (r?.width) {
    const w = Math.min(440, innerWidth - 20);
    Object.assign(p.el.style, { top: r.top - 2 + "px", width: w + "px", left: Math.max(10, r.right - w) + "px" });
  }
  paint(p);
  input.focus();
  try {
    [p.files] = await Promise.all([workspaceFiles(), refreshWorkspace()]);
  } catch (e) {
    p.error = String(e);
  }
  paint(p);
}

export function closePalette() {
  if (!P) return;
  closePicker();
  P.el.remove();
  P.behind.remove();
  P = null;
}

function paint(p) {
  if (p !== P) return;
  const commands = ofCommands(p);
  p.foot.textContent = commands ? "⏎ run" : "⏎ open as a tab";
  p.where.paint();
  if (commands) p.where.hidden = true;
  const { all, res } = commands ? commandResults(p) : searchResults({ files: p.files, plugins: p.plugins, query: p.input.value, sel: p.sel, scope: p.scope, go: p.go, error: p.error });
  p.all = all;
  p.res.replaceWith(res);
  p.res = res;
  res.querySelector(".it.on")?.scrollIntoView({ block: "nearest" });
}

/** The Commands that apply to the Card that had Focus, matching what's typed after the `>`, each
 *  with its key: as `searchResults` returns them. */
function commandResults(p) {
  const all = commandsFor(p.card, p.input.value.slice(COMMAND_MARK.length));
  const row = (command, i) => h("div", { class: "it" + (i === p.sel ? " on" : ""), onmousedown: (e) => { e.preventDefault(); p.go(command); } },
    h("span", { class: "nm" }, command.name), h("span", { class: "p" }, shortcut(command)));
  const res = h("div", { class: "res" }, all.length ? [h("div", { class: "sec" }, "Commands"), all.map(row)] : h("div", { class: "none" }, "No Command matches"));
  return { all, res };
}
