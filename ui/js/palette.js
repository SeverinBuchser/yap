// ⌘P: search the Workspace's files, and the History and Terminals, from the title bar's search
// button. What you pick becomes a new tab on the Card used last; a file already open in a Viewer
// is shown where it is.

import { h } from "./dom.js";
import { workspaceFiles } from "./backend.js";
import { EVERYWHERE, scopePicker, searchResults, searchIcon } from "./search.js";
import { refreshWorkspace } from "./workspace.js";
import { closePicker } from "./picker.js";

/** The search, while it's open: its elements, and what's in it. */
let P = null;

/** Whether the search is open. */
export const paletteOpen = () => P !== null;

/** Opens the search over the Workspace. `openPicked(what)` opens what was picked: `{ file }` or
 *  `{ view }`, the view being "history", "find" or "terminal". */
export async function openPalette(openPicked) {
  closePalette();
  const input = h("input", { placeholder: "Open a file, the History, a Terminal…" });
  const p = (P = { files: null, sel: 0, all: [], error: null, scope: EVERYWHERE, input, res: h("div", { class: "res" }) });
  p.go = (item) => {
    closePalette();
    openPicked(item.view ? { view: item.view } : { file: { root: item.root, path: item.path } });
  };
  const where = scopePicker(p, () => { p.sel = 0; paint(p); }, () => input.focus());
  input.addEventListener("input", () => { p.sel = 0; paint(p); });
  input.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      p.sel = (p.sel + (e.key === "ArrowDown" ? 1 : -1) + p.all.length) % Math.max(1, p.all.length);
      paint(p);
    }
    if (e.key === "Tab" && !e.shiftKey) { e.preventDefault(); where.openMenu(); }
    if (e.key === "Enter" && p.all[p.sel]) p.go(p.all[p.sel]);
    if (e.key === "Escape") { e.stopPropagation(); closePalette(); }
  });
  const foot = h("div", { class: "foot" }, h("span", {}, "⏎ open as a tab"));
  p.el = h("div", { id: "palette", class: "palette opening" }, h("label", { class: "qrow" }, searchIcon(17), input, where), p.res, foot);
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
  where.paint();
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
  const { all, res } = searchResults({ files: p.files, query: p.input.value, sel: p.sel, scope: p.scope, go: p.go, error: p.error });
  p.all = all;
  p.res.replaceWith(res);
  p.res = res;
  res.querySelector(".it.on")?.scrollIntoView({ block: "nearest" });
}
