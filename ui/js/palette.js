// ⌘P: search the Project's files and open one, in a Viewer, a new Viewer, or a new Split.

import { h, base, dir } from "./dom.js";
import { projectFiles, sessionProject } from "./backend.js";
import { icon, kindOf } from "./render.js";
import { focusedViewer, wouldFit, parentOf } from "./layout.js";
import { openFile } from "./viewer.js";

const P = { open: false, target: null, split: null, root: null, files: [], q: "", sel: 0, fresh: false, error: null };

/** Whether the file search is open. */
export const paletteOpen = () => P.open;

/**
 * Opens the file search. `target` is the node it was opened from: ⏎ opens the file in it when
 * it's a Viewer. With `split` ("right" or "bottom") the file opens in a new Card on that side of
 * `target` instead.
 */
export async function openPalette(target = null, split = null) {
  Object.assign(P, { open: true, target, split, q: "", sel: 0, fresh: true, files: [], error: null });
  draw();
  try {
    P.root = target?.card.closable ? target.card.file.root : (await sessionProject()).root;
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

/** Files whose path contains what was typed; only when there are none, files containing all its
 *  letters. Changed files first. */
function matches() {
  const q = P.q.toLowerCase();
  const exact = P.files.filter((f) => f.path.toLowerCase().includes(q));
  const found = exact.length ? exact : P.files.filter((f) => [...q].every((c) => f.path.toLowerCase().includes(c)));
  return { changed: found.filter((f) => f.change && f.change !== "deleted"), rest: found.filter((f) => !f.change) };
}

function draw() {
  document.getElementById("palette")?.remove();
  document.getElementById("quickcatch")?.remove();
  if (!P.open) return;
  const stage = document.getElementById("stage");
  const { changed, rest } = matches();
  const all = [...changed, ...rest].slice(0, 200);
  const into = !P.split && P.target?.card.closable ? P.target : null;
  const go = (f, e) => {
    P.open = false;
    draw();
    const file = { root: P.root, path: f.path };
    if (P.split) openFile(file, { beside: P.target, zone: P.split });
    else openFile(file, { into: into || (focusedViewer() ?? null), newCard: e.metaKey });
  };
  const row = (f) => {
    const i = all.indexOf(f);
    return h("div", { class: "it" + (i === P.sel ? " on" : ""), onmousedown: (e) => go(f, e) },
      icon(kindOf(f.path)), base(f.path), f.change ? h("span", { class: `stat st-${f.change[0].toUpperCase()}` }, f.change === "added" ? "new" : "changed") : "", h("span", { class: "p" }, dir(f.path)));
  };
  const input = h("input", { placeholder: P.split ? `Open a file in a new Card ${P.split === "right" ? "to the right" : "below"}…` : into ? "Open a file in this Viewer…" : "Open a file…", value: P.q });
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
  const results = P.error ? h("div", { class: "sec" }, P.error)
    : !P.files.length ? h("div", { class: "sec" }, "Listing files…")
    : [changed.length ? h("div", { class: "sec" }, "Changed since the last commit") : "", changed.slice(0, 200).map(row),
      rest.length ? h("div", { class: "sec" }, "Files") : "", rest.slice(0, Math.max(0, 200 - changed.length)).map(row)];
  const where = P.split === "right" ? "to the right" : "below";
  const foot = P.split ? h("div", { class: "foot" }, h("span", {}, `⏎ new Card ${where}`))
    : h("div", { class: "foot" }, h("span", {}, "⏎ ", into || focusedViewer() ? "open in this Viewer" : "open"), h("span", {}, "⌘⏎ new Card"));
  if (P.split && !wouldFit(null, besideTarget(P.target), P.split)) {
    foot.classList.add("warn");
    foot.append(h("span", {}, "no room yet: it'll be a tab until the window is bigger"));
  }
  const pal = h("div", { id: "palette", class: "palette" + (P.fresh ? " opening" : "") }, input, h("div", { class: "res" }, results), foot);
  P.fresh = false;
  stage.append(h("div", { id: "quickcatch", onmousedown: closePalette }), pal);
  // Drop it from the button that opened it.
  const button = P.target?.card.el.querySelector(P.split ? ".splits" : P.target.card.closable ? ".searchbtn" : ".openbtn");
  const r = button?.getBoundingClientRect(), st = stage.getBoundingClientRect();
  if (r?.width) {
    const w = Math.min(440, st.width - 20);
    pal.style.top = r.top - st.top - 2 + "px";
    pal.style.right = Math.max(10, Math.min(st.right - r.right, st.width - w - 10)) + "px";
  }
  input.focus();
  input.setSelectionRange(P.q.length, P.q.length);
}

const besideTarget = (n) => { const p = parentOf(n.id); return p && p.type === "stack" ? p : n; };
