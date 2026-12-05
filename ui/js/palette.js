// ⌘P: search the Project's files, and the History and Terminals, from the title bar's search
// button. A file opens in the Viewer used last (⌘⏎ in a new one); anything else in a new Card.

import { h } from "./dom.js";
import { projectFiles } from "./backend.js";
import { focusedViewer } from "./layout.js";
import { openFile } from "./viewer.js";
import { searchResults, searchIcon } from "./search.js";

const P = { open: false, root: null, files: null, q: "", sel: 0, fresh: false, error: null, openView: null };

/** Whether the search is open. */
export const paletteOpen = () => P.open;

/**
 * Opens the search over the Project at `root` (a promise of its path). `openView(view, root)` opens
 * a picked view ("history" or "terminal") in a new Card.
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
  const into = focusedViewer();
  const go = (item, e) => {
    if (!P.root) return;
    closePalette();
    if (item.view) P.openView(item.view, P.root);
    else openFile({ root: P.root, path: item.path }, { into, newCard: e.metaKey });
  };
  const { all, res } = searchResults({ files: P.files, query: P.q, sel: P.sel, go, error: P.error });
  const input = h("input", { placeholder: into ? "Open a file in the Viewer, the History, a Terminal…" : "Open a file, the History, a Terminal…", value: P.q });
  input.addEventListener("input", () => { P.q = input.value; P.sel = 0; draw(); });
  input.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      P.sel = (P.sel + (e.key === "ArrowDown" ? 1 : -1) + all.length) % Math.max(1, all.length);
      draw();
    }
    if (e.key === "Enter" && all[P.sel]) go(all[P.sel], e);
    if (e.key === "Escape") { e.stopPropagation(); closePalette(); }
  });
  const foot = h("div", { class: "foot" }, h("span", {}, "⏎ ", into ? "open in the Viewer" : "open"), h("span", {}, "⌘⏎ new Card"));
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
