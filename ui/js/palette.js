// ⌘P: search the Project's files, and the History and Terminals, from the title bar's search
// button. What you pick becomes a new tab on the Card used last; a file already open in a Viewer
// is shown where it is.

import { h } from "./dom.js";
import { projectFiles } from "./backend.js";
import { searchResults, searchIcon } from "./search.js";

const P = { open: false, root: null, files: null, q: "", sel: 0, fresh: false, error: null, openView: null };

/** Whether the search is open. */
export const paletteOpen = () => P.open;

/**
 * Opens the search over the Project at `root` (a promise of its path). `open(what)` opens what was
 * picked: `{ file }` or `{ view, root }`, the view being "history" or "terminal".
 */
export async function openPalette(root, openView) {
  Object.assign(P, { open: true, root: null, files: null, q: "", sel: 0, fresh: true, error: null, openView });
  draw();
  try {
    P.root = await root;
    P.files = await projectFiles(P.root);
  } catch (e) {
    P.error = String(e);
  }
  if (P.open) draw();
}

export function closePalette() {
  if (!P.open) return;
  P.open = false;
  draw();
}

function draw() {
  document.getElementById("palette")?.remove();
  document.getElementById("quickcatch")?.remove();
  if (!P.open) return;
  const go = (item) => {
    if (!P.root) return;
    closePalette();
    P.openView(item.view ? { view: item.view, root: P.root } : { file: { root: P.root, path: item.path } });
  };
  const { all, res } = searchResults({ files: P.files, query: P.q, sel: P.sel, go, error: P.error });
  const input = h("input", { placeholder: "Open a file, the History, a Terminal…", value: P.q });
  input.addEventListener("input", () => { P.q = input.value; P.sel = 0; draw(); });
  input.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      P.sel = (P.sel + (e.key === "ArrowDown" ? 1 : -1) + all.length) % Math.max(1, all.length);
      draw();
    }
    if (e.key === "Enter" && all[P.sel]) go(all[P.sel]);
    if (e.key === "Escape") { e.stopPropagation(); closePalette(); }
  });
  const foot = h("div", { class: "foot" }, h("span", {}, "⏎ open as a tab"));
  const pal = h("div", { id: "palette", class: "palette" + (P.fresh ? " opening" : "") }, h("label", { class: "qrow" }, searchIcon(17), input), res, foot);
  P.fresh = false;
  document.body.append(h("div", { id: "quickcatch", onmousedown: closePalette }), pal);
  // Drop it from the title bar's search button, lined up with its right edge.
  const r = document.querySelector("#titlebar .barsearch")?.getBoundingClientRect();
  if (r?.width) {
    const w = Math.min(440, innerWidth - 20);
    Object.assign(pal.style, { top: r.top - 2 + "px", width: w + "px", left: Math.max(10, r.right - w) + "px" });
  }
  res.querySelector(".it.on")?.scrollIntoView({ block: "nearest" });
  input.focus();
  input.setSelectionRange(P.q.length, P.q.length);
}
