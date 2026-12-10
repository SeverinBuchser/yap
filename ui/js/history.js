// The History: a Card listing the commits of one checkout in the Workspace, newest first, with the uncommitted Changes on
// top, and the files the chosen commit changed; a file unfolds into its diff. Narrowed to one file,
// it's that file's History. Three views, like a Viewer's modes: Commits, Changes, Both.

import { h, esc, base, dir } from "./dom.js";
import { historyLog, commitFiles, uncommittedFiles, historyBranch, readCommitFile, readFile } from "./backend.js";
import { diffView } from "./render.js";
import { closeCard, nodeOfCard, refresh } from "./layout.js";
import { hooks, openFile } from "./viewer.js";
import { promptBar, addReference, waitBadge, endWaits } from "./promptbar.js";
import { W, badgeText, historyPlaces } from "./workspace.js";
import { picker } from "./picker.js";
import { CHEVRON, HISTORY, iconOf, viewSwitch } from "./icons.js";

const VIEWS = [["log", "Commits"], ["commit", "Changes"], ["both", "Both"]];
/** The entry for the uncommitted Changes, listed above the newest commit. */
const WORKING = "working";
/** How often an open History looks for new commits and Changes. */
const POLL_MS = 4000;

const when = (iso) => new Date(iso).toLocaleString("en-GB", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
const plural = (n, one) => `${n} ${one}${n === 1 ? "" : "s"}`;

export class History {
  kind = "history";

  /** The History of the Place at `root`; with `filter` (a path), only that file's commits; with
   *  `commit` (a full hash), that commit selected. */
  constructor(root, { filter = null, commit = null } = {}) {
    Object.assign(this, { rootPath: root, filter, view: filter || commit ? "commit" : "log", sel: null, open: null, want: commit });
    this.commits = null;
    this.working = [];
    this.files = new Map();
    this.diffs = new Map();
    this.head = h("div", { class: "toolbar head" });
    this.body = h("div", { class: "grow git" });
    this.el = h("div", { class: "card history" }, this.head, this.body, promptBar(this));
    this.where = picker({
      items: historyPlaces,
      current: () => historyPlaces().find((p) => p.root === this.rootPath),
      onPick: (place) => this.setRoot(place.root),
      title: "Whose History to show",
    });
    this.load();
    this.timer = setInterval(() => { if (this.el.isConnected && document.hasFocus()) this.load(); }, POLL_MS);
  }

  closable() { return true; }
  saved() { return { kind: "history", root: this.rootPath, path: this.filter }; }
  label() { return this.filter ? `History · ${base(this.filter)}${badgeText(this.rootPath)}` : `History${badgeText(this.rootPath)}`; }
  title() { return this.filter ? `The History of ${this.filter}` : "The History"; }
  iconEl() { return iconOf(HISTORY); }
  badges() { return waitBadge(this); }
  dispose() { clearInterval(this.timer); endWaits(this); }

  /** Narrows the History to `filter` (a path, or null for every commit), from the newest, or from
   *  `commit` (a full hash) when given. */
  show(filter, commit = null) {
    Object.assign(this, { filter, view: filter || commit ? "commit" : "log", sel: null, open: null, want: commit });
    this.commits = null;
    this.load();
  }

  /** Shows the History of the Place at `root` instead. */
  setRoot(root) {
    if (root === this.rootPath) return;
    this.rootPath = root;
    this.working = [];
    this.files.clear();
    this.diffs.clear();
    this.show(null);
  }

  /** The entries listed: the uncommitted Changes (when there are some for the filter), then the
   *  commits. */
  entries() {
    const working = this.working.filter((f) => !this.filter || f.path === this.filter);
    const head = working.length ? [{ hash: WORKING, subject: "Uncommitted Changes", body: "", refs: [], working: true }] : [];
    return [...head, ...(this.commits || [])];
  }

  async load() {
    const { filter, rootPath } = this;
    try {
      const [commits, working, branch] = await Promise.all([historyLog(this.rootPath, filter), uncommittedFiles(this.rootPath), historyBranch(this.rootPath)]);
      if (filter !== this.filter || rootPath !== this.rootPath) return;
      const same = JSON.stringify([commits, working, branch]) === JSON.stringify([this.commits, this.working, this.branch]);
      Object.assign(this, { commits, working, branch, error: null });
      if (same) return;
      // The uncommitted Changes moved on: read their files and diffs again.
      this.files.delete(WORKING);
      for (const k of [...this.diffs.keys()]) if (k.startsWith(WORKING)) this.diffs.delete(k);
    } catch (e) {
      this.error = String(e);
    }
    const list = this.entries();
    // A commit the CLI asked for is selected once it's listed.
    if (this.want && this.commits) {
      const want = this.want;
      this.want = null;
      if (list.some((c) => c.hash === want)) { this.select(want); return; }
    }
    if (!list.some((c) => c.hash === this.sel)) this.select(list[0]?.hash ?? null);
    else this.paint();
  }

  /** Chooses the entry `hash`, and unfolds its file when it has only one (or the filter's). */
  async select(hash) {
    this.sel = hash;
    this.open = this.filter;
    this.paint();
    const files = await this.filesOf(hash);
    if (this.sel !== hash) return;
    if (!this.open && files?.length === 1) this.open = files[0].path;
    this.paint();
  }

  /** The files entry `hash` changed, read once. */
  async filesOf(hash) {
    if (!hash) return [];
    if (!this.files.has(hash)) {
      this.files.set(hash, (hash === WORKING ? uncommittedFiles(this.rootPath) : commitFiles(this.rootPath, hash)).catch((e) => ({ error: String(e) })));
    }
    return this.files.get(hash);
  }

  /** The diff of `file` in entry `hash`, read once. */
  diffOf(hash, file) {
    const k = `${hash}\n${file.path}`;
    if (!this.diffs.has(k)) {
      const read = hash === WORKING
        ? readFile(this.rootPath, file.path).catch(() => ({ path: file.path, text: "", originalText: "", binary: false }))
        : readCommitFile(this.rootPath, hash, file.path, file.change);
      this.diffs.set(k, read.catch((e) => ({ error: String(e) })));
    }
    return this.diffs.get(k);
  }

  /** Steps to the entry `step` below (1, older) or above (-1, newer) the one chosen. */
  step(step) {
    const list = this.entries(), i = list.findIndex((c) => c.hash === this.sel), next = list[i + step];
    if (next) this.select(next.hash);
  }

  setView(view) {
    this.view = view;
    this.paint();
  }

  /** The keys the History takes while it's the Card used last. Returns whether it took `e`. */
  onKey(e) {
    if (e.key === "Escape") closeCard(nodeOfCard(this));
    else if (e.key === "ArrowUp" || e.key === "ArrowDown") this.step(e.key === "ArrowUp" ? -1 : 1);
    else if (e.key === "ArrowLeft" || e.key === "ArrowRight") this.step(e.key === "ArrowLeft" ? 1 : -1);
    else if (e.key === "Tab") { const keys = VIEWS.map(([k]) => k); this.setView(keys[(keys.indexOf(this.view) + 1) % keys.length]); }
    else return false;
    return true;
  }

  paint() {
    this.where.paint();
    const list = this.entries(), at = list.findIndex((c) => c.hash === this.sel), cur = list[at];
    this.head.replaceChildren(
      h("button", { class: "nav", title: "Older (←)", disabled: at < 0 || at >= list.length - 1, onclick: () => this.step(1) }, "‹"),
      h("button", { class: "nav", title: "Newer (→)", disabled: at <= 0, onclick: () => this.step(-1) }, "›"),
      iconOf(HISTORY), h("b", {}, "History"), this.where,
      this.filter ? h("span", { class: "chip filter", title: `Only the commits that changed ${this.filter}` }, base(this.filter), h("button", { title: "Show every commit", onclick: () => this.show(null) }, "✕"))
        : this.branch ? h("span", { class: "crumbs branch" }, this.branch) : "",
      h("div", { class: "spacer" }), viewSwitch(VIEWS, this.view, (k) => this.setView(k)),
      ...hooks.headButtons(this),
      h("button", { class: "chip", title: "Close (Esc)", onclick: () => closeCard(nodeOfCard(this)) }, "✕"));
    this.body.className = `grow git v-${this.view}`;
    if (this.error) { this.body.replaceChildren(h("div", { class: "none" }, this.error)); return; }
    if (!this.commits) { this.body.replaceChildren(h("div", { class: "none" }, "Reading the History…")); return; }
    if (!list.length) { this.body.replaceChildren(h("div", { class: "none" }, this.filter ? `${this.filter} has no commits` : "No commits yet, and nothing changed")); return; }
    const scroll = [...this.body.querySelectorAll(".cms, .cdw")].map((x) => [x.className, x.scrollTop]);
    this.body.replaceChildren(this.view !== "commit" ? this.listEl(list, cur) : "", this.view !== "log" && cur ? this.detailsEl(cur) : "");
    for (const [cls, top] of scroll) { const x = this.body.querySelector(`.${cls}`); if (x) x.scrollTop = top; }
    refresh();
  }

  listEl(list, cur) {
    return h("div", { class: "cms" }, list.map((c, i) => h("div", {
      class: "cm" + (c === cur ? " on" : "") + (c.working ? " wt" : ""),
      // In the list alone, picking a commit shows its Changes.
      onclick: () => { if (this.view === "log") this.view = "commit"; this.select(c.hash); },
    },
      h("span", { class: "lane" + (i === 0 ? " first" : "") + (i === list.length - 1 && c.root ? " last" : "") }, h("i")),
      h("div", { class: "cm-main" },
        h("div", { class: "cm-subj" }, h("span", { class: "s" }, c.subject), c.refs.map((r) => h("span", { class: "ref-tag" + (r.startsWith("HEAD") ? " head" : "") }, r))),
        h("div", { class: "cm-meta" }, c.working ? `${plural(this.working.length, "file")} changed, not committed` : `${c.short} · ${c.author} · ${when(c.date)}`)))));
  }

  detailsEl(cur) {
    const files = h("div", {}, h("div", { class: "cf-none" }, "Reading the files…"));
    this.filesOf(cur.hash).then((list) => {
      if (this.sel !== cur.hash) return;
      if (list.error) { files.replaceChildren(h("div", { class: "cf-none" }, list.error)); return; }
      files.replaceChildren(h("div", { class: "cd-files" }, `${plural(list.length, "file")} changed`), ...list.flatMap((f) => this.fileEls(cur, f)));
    });
    return h("div", { class: "cdw" },
      h("div", { class: "cd-head" },
        h("div", { class: "cd-subj" }, cur.subject),
        cur.body ? h("div", { class: "cd-body" }, cur.body) : "",
        h("div", { class: "cd-meta" },
          cur.working ? h("span", {}, "Not committed yet") : [h("span", { class: "hash", title: cur.hash }, cur.short), h("span", {}, `${cur.author} · ${when(cur.date)}`)],
          h("div", { class: "spacer" }),
          h("button", { class: "chip mini", title: "Reference this in the next prompt", onclick: () => this.reference(cur) }, "Reference"))),
      files);
  }

  /** Adds entry `cur` to the next Prompt or Reply, saying which checkout it's in unless that's the
   *  Workspace root's. */
  reference(cur) {
    const what = cur.working ? "the uncommitted changes" : `commit ${cur.short} ("${cur.subject}")`;
    const commit = cur.working ? "uncommitted" : cur.hash;
    const elsewhere = this.rootPath !== W.root;
    addReference({
      chip: `@${cur.working ? "uncommitted" : cur.short}${badgeText(this.rootPath)}`,
      file: elsewhere ? { root: this.rootPath, path: "" } : null,
      say: (path) => (elsewhere ? `${what} in ${path}` : what),
      ref: (path) => (elsewhere ? { commit, path } : { commit }),
    });
  }

  fileEls(cur, f) {
    const open = this.open === f.path;
    const row = h("div", { class: "cf" + (open ? " on" : ""), onclick: () => { this.open = open ? null : f.path; this.paint(); } },
      h("span", { class: "chev", html: CHEVRON }), h("span", { class: `gst st-${f.change[0].toUpperCase()}` }, f.change[0].toUpperCase()),
      h("span", { class: "cf-path", title: f.path, html: `${dir(f.path) ? `<span class="d">${esc(dir(f.path))}/</span>` : ""}${esc(base(f.path))}` }),
      h("span", { class: "stat" }, f.lines ? [h("i", {}, `+${f.lines[0]}`), " ", f.lines[1] ? h("u", {}, `−${f.lines[1]}`) : ""] : h("span", { class: "d" }, "binary")),
      f.change !== "deleted" ? h("button", { class: "chip mini", title: "Open the file as it is now, in a new Card", onclick: (e) => { e.stopPropagation(); openFile({ root: this.rootPath, path: f.path }, { newCard: true }); } }, "Open") : "");
    if (!open) return [row];
    const diff = h("div", { class: "cf-none" }, "Reading the diff…");
    this.diffOf(cur.hash, f).then((data) => {
      if (data.error) diff.replaceWith(h("div", { class: "cf-none" }, data.error));
      else if (data.binary) diff.replaceWith(h("div", { class: "cf-none" }, "A binary file: no diff to show."));
      else diff.replaceWith(diffView(data));
    });
    return [row, diff];
  }
}
