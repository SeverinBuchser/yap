// The Find Card (⇧⌘F): finds text in the files of the whole Workspace. Its matches are grouped by
// file; picking one opens the file at it in a Viewer, and the Find Card stays.

import { h, base, dir } from "./dom.js";
import { findText } from "./backend.js";
import { icon, kindOf } from "./render.js";
import { closeCard, nodeOfCard, refresh } from "./layout.js";
import { hooks, lookAt } from "./viewer.js";
import { badgeEls, refreshWorkspace } from "./workspace.js";
import { EVERYWHERE, scopePicker, searchIcon } from "./search.js";
import { onOptions, optionButton, options } from "./find.js";

/** How long after you typed it starts to find. */
const TYPING_PAUSE = 180;

const keyOf = (file) => `${file.root}\n${file.path}`;

export class FindCard {
  kind = "find";

  constructor() {
    Object.assign(this, { scope: EVERYWHERE, found: null, error: null, finding: false, folded: new Set(), sel: -1, rows: [], run: 0 });
    this.input = h("input", { placeholder: "Find in the Workspace's files", spellcheck: "false", autocorrect: "off", autocapitalize: "off" });
    this.input.addEventListener("input", () => {
      clearTimeout(this.timer);
      this.timer = setTimeout(() => this.find(), TYPING_PAUSE);
    });
    this.input.addEventListener("keydown", (e) => this.key(e));
    this.where = scopePicker(this, () => this.find(), () => this.input.focus());
    const toggles = [optionButton("matchCase", "Aa", "Match case"), optionButton("regex", ".*", "Regex")];
    this.unlisten = onOptions(() => { for (const t of toggles) t.paint(); this.find(); });
    this.status = h("div", { class: "status" });
    this.results = h("div", { class: "res" });
    this.head = h("div", { class: "toolbar head" }, h("span", { class: "grip" }, "⠿"), searchIcon(14), h("b", {}, "Find"), h("div", { class: "spacer" }),
      ...hooks.headButtons(this),
      h("button", { class: "chip", title: "Close (Esc)", onclick: () => closeCard(nodeOfCard(this)) }, "✕"));
    this.row = h("label", { class: "qrow" }, searchIcon(17), this.input, toggles, this.where);
    this.el = h("div", { class: "card findcard" }, this.head, h("div", { class: "searchview z-center" }, this.row, this.status, this.results));
    this.paint();
    refreshWorkspace().then(() => this.where.paint()).catch((e) => console.error("yap:", e));
  }

  closable() { return true; }
  label() { return this.input.value ? `Find · ${this.input.value}` : "Find"; }
  title() { return "Find in the Workspace's files"; }
  iconEl() { return searchIcon(12); }
  saved() { return { kind: "find" }; }
  findable() { this.focus(); return false; }
  focus() { this.input.focus(); this.input.select(); }
  dispose() {
    this.run++;
    clearTimeout(this.timer);
    this.unlisten();
  }

  /** The keys it takes while it's the Card used last and the cursor isn't in its field. */
  onKey(e) {
    if (e.key !== "Escape") return false;
    closeCard(nodeOfCard(this));
    return true;
  }

  /** Looks for `text`. */
  look(text) {
    this.input.value = text;
    this.find();
  }

  /** Finds what's in the field now. */
  async find() {
    clearTimeout(this.timer);
    const run = ++this.run, text = this.input.value;
    this.finding = true;
    this.paintStatus();
    let found = null, error = null;
    try {
      found = text ? await findText(text, options, this.scope.roots) : null;
    } catch (e) {
      error = String(e);
    }
    // Something else was looked for meanwhile.
    if (run !== this.run) return;
    Object.assign(this, { found, error, finding: false, sel: -1 });
    this.folded.clear();
    this.paint();
    // Its tab names what it found.
    if (nodeOfCard(this)) refresh();
  }

  key(e) {
    if (e.isComposing) return;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      this.select(this.sel + (e.key === "ArrowDown" ? 1 : -1));
    } else if (e.key === "Tab" && !e.shiftKey) {
      e.preventDefault();
      this.where.openMenu();
    } else if (e.key === "Enter") {
      // On a match it opens it; in the field, it finds again.
      if (this.rows[this.sel]) this.pick(this.rows[this.sel]);
      else this.find();
    } else if (e.key === "Escape") {
      e.stopPropagation();
      closeCard(nodeOfCard(this));
    }
  }

  /** Goes to match `i`; above the first one is the field. */
  select(i) {
    this.rows[this.sel]?.el.classList.remove("on");
    this.sel = Math.max(-1, Math.min(i, this.rows.length - 1));
    this.rows[this.sel]?.el.classList.add("on");
    this.rows[this.sel]?.el.scrollIntoView({ block: "nearest" });
  }

  /** Opens `row`'s match only to look at it: where a Viewer shows its file, else in the Loose
   *  Viewer, never over this Card (ADR 0018). */
  pick({ file, match }) {
    lookAt({ root: file.root, path: file.path }, { opener: nodeOfCard(this) }).card.reveal(match);
  }

  paintStatus() {
    const n = this.found?.files.reduce((sum, f) => sum + f.matches.length, 0) ?? 0, files = this.found?.files.length ?? 0;
    this.row.classList.toggle("bad", !!this.error);
    const text = this.error ? this.error : !this.input.value ? "" : this.found?.more ? `The first ${n} matches: there are more`
      : this.found && n ? `${n} match${n === 1 ? "" : "es"} in ${files} file${files === 1 ? "" : "s"}` : this.finding ? "Finding…" : this.found ? "No results" : "";
    this.status.textContent = text;
    this.status.classList.toggle("bad", !!this.error);
  }

  paint() {
    this.paintStatus();
    this.rows = [];
    const top = this.results.scrollTop;
    this.results.replaceChildren(...(this.found?.files ?? []).map((file) => this.fileEl(file)));
    this.results.scrollTop = this.sel < 0 && !this.folded.size ? 0 : top;
    this.select(this.sel);
  }

  fileEl(file) {
    const folded = this.folded.has(keyOf(file));
    const fold = () => {
      if (!this.folded.delete(keyOf(file))) this.folded.add(keyOf(file));
      // The match you were on, wherever it is now.
      const on = this.rows[this.sel]?.match;
      this.sel = -1;
      this.paint();
      this.select(this.rows.findIndex((r) => r.match === on));
    };
    return h("div", { class: "ff" },
      h("div", { class: "it file", title: file.path, onmousedown: (e) => { e.preventDefault(); fold(); } },
        h("span", { class: "tw" }, folded ? "▸" : "▾"), icon(kindOf(file.path)), h("span", { class: "nm" }, base(file.path)), badgeEls(file.root),
        file.change ? h("span", { class: `stat st-${file.change[0].toUpperCase()}` }, file.change === "added" ? "new" : "changed") : "",
        h("span", { class: "cnt" }, file.matches.length), h("span", { class: "p" }, dir(file.path))),
      folded ? "" : file.matches.map((match) => this.matchEl(file, match)));
  }

  matchEl(file, match) {
    const i = this.rows.length;
    const el = h("div", { class: "it match", onmousedown: (e) => { e.preventDefault(); this.select(i); this.pick(this.rows[i]); } },
      h("span", { class: "ln" }, match.line), h("span", { class: "tx" }, match.before, h("b", {}, match.text), match.after));
    this.rows.push({ el, file, match });
    return el;
  }
}
