// A Viewer: a Card showing one file of the Workspace, in its modes (rendered, source, Change), with
// its own history, a prompt bar, and a reload whenever the file changes on disk. A Viewer opened only
// to look at a file is the Loose Viewer until you keep it (ADR 0018).

import { h, esc, base, dir, toast } from "./dom.js";
import { readFile, resolveFile, watchFile, openLink } from "./backend.js";
import { kindOf, icon, modesFor, defaultMode, visualView, codeView, diffView, changeStats, linkTarget, imageUrl } from "./render.js";
import { L, addCard, openCard, closeCard, leaves, nodeOfCard, touch, refresh } from "./layout.js";
import { viewSwitch } from "./icons.js";
import { newCardClick } from "./keys.js";
import { W, badgeText, badgeEls, isOutside, fileName } from "./workspace.js";
import { highlightRanges, scrollTo, textOf } from "./find.js";
import { promptBar, offerReference, waitBadge, endWaits } from "./promptbar.js";

/** What main.js provides: the buttons for a Card's top bar (`headButtons(card)`), and
 *  `replaceWith(node, what)`, which puts a new Card for `what` (`{ file }` or `{ view }`) in
 *  node's place. */
export const hooks = { headButtons: () => [], replaceWith: () => {} };

/** The mode chosen for each file, so it stays when the file comes back. */
const chosenMode = new Map();
const fileKey = (file) => `${file.root}\n${file.path}`;
/** How long a Viewer waits after a change on disk before reloading: one save can report several
 *  times. */
const RELOAD_DELAY = 120;

export class Viewer {
  kind = "viewer";

  /** A Viewer of `file` (`{ root, path }`), with a history of `files` it's one of when given; the
   *  Loose Viewer when `loose`. */
  constructor(file, files = [file], { loose = false } = {}) {
    this.loose = loose;
    this.hist = files;
    this.hi = files.indexOf(file);
    /** Whether the file's Place is in the Workspace. */
    this.there = W.places.some((p) => p.root === file.root);
    this.urls = [];
    this.head = h("div", { class: "toolbar head" });
    this.body = h("div", { class: "grow body" });
    this.composer = promptBar(this);
    this.el = h("div", { class: "card viewer" + (loose ? " loose" : "") }, this.head, this.body, this.composer);
    this.head.addEventListener("dblclick", (e) => { if (!e.target.closest("button, .seg")) this.keep(); });
    this.body.addEventListener("mouseup", (e) => setTimeout(() => offerReference(e, this), 0));
    this.body.addEventListener("click", (e) => this.followLink(e));
    this.load();
  }

  get file() {
    return this.hist[this.hi];
  }
  closable() {
    return true;
  }

  /** The Viewer that was saved as `saved`. */
  static restore({ files, at, mode, loose = false }) {
    if (mode) chosenMode.set(fileKey(files[at]), mode);
    return new Viewer(files[at], files, { loose });
  }

  /** Keeps it, if it's the Loose Viewer: the next file opened only to look leaves it be. */
  keep() {
    if (!this.loose) return;
    this.loose = false;
    this.el.classList.remove("loose");
    refresh();
  }

  /** Whether an Agent waits on it for your Reply. */
  waited() {
    return this.waits.length > 0;
  }

  /** Whether there's text to find in it. A page is sandboxed, so it's found in its source. */
  findable() {
    if (!this.data || this.data.binary) return false;
    const kind = kindOf(this.file.path);
    if (kind === "html" && this.mode() === "visual") this.setMode("code");
    return this.mode() !== "visual" || !["svg", "image"].includes(kind);
  }

  /** What's saved of it. */
  saved() {
    return { kind: "viewer", files: this.hist.map(({ root, path }) => ({ root, path })), at: this.hi, mode: chosenMode.get(fileKey(this.file)) ?? null, loose: this.loose };
  }

  /** Reads the file again if its Place joined or left the Workspace. */
  workspaceChanged(roots) {
    const there = roots.has(this.file.root);
    if (this.there === there) return;
    this.there = there;
    // The watch ended with the Place.
    this.watching = null;
    this.load({ keepScroll: true });
  }

  /** The keys a Viewer takes while it's the Card used last: Esc closes it, Tab shows the next
   *  mode, ← and → go through its history. Returns whether it took `e`. */
  onKey(e) {
    if (e.key === "Escape") closeCard(nodeOfCard(this));
    else if (e.key === "Tab") this.nextMode();
    else if (e.key === "ArrowLeft" || e.key === "ArrowRight") this.nav(e.key === "ArrowLeft" ? -1 : 1);
    else return false;
    return true;
  }
  label() {
    return base(this.file.path) + badgeText(this.file.root);
  }
  title() {
    return fileName(this.file) + badgeText(this.file.root);
  }
  iconEl() {
    return icon(kindOf(this.file.path));
  }
  badges() {
    return waitBadge(this);
  }

  /** Shows `file` here, after the ones before it in the history. */
  open(file) {
    if (fileKey(this.file) === fileKey(file)) return;
    this.hist = [...this.hist.slice(0, this.hi + 1), file];
    this.hi = this.hist.length - 1;
    this.load();
  }

  /** Shows `match` (`{ line, start, end }`) in the source, highlighted. */
  reveal(match) {
    this.target = { file: this.file, match };
    // Before the file is read, it's shown once it is.
    if (this.data && fileKey(this.data) === fileKey(this.file)) this.setMode("code");
    else chosenMode.set(fileKey(this.file), "code");
  }

  /** Scrolls to the match to reveal, once the source it's in is drawn. */
  showTarget() {
    const source = this.body.querySelector("pre.hl");
    if (!this.target || !this.data || !source) return;
    const { file, match } = this.target;
    this.target = null;
    if (file !== this.file) return;
    const page = textOf(source), lines = page.text.split("\n", match.line);
    if (lines.length < match.line) return;
    const start = lines.slice(0, -1).reduce((sum, l) => sum + l.length + 1, 0);
    // The file may have changed since it was found.
    const end = start + Math.min(match.end, lines.at(-1).length), from = Math.min(start + match.start, end);
    const range = page.range(from, end);
    highlightRanges("found", [range]);
    scrollTo(range, this.body);
  }

  /** Goes back (`-1`) or forward (`1`) in the history. */
  nav(step) {
    const i = this.hi + step;
    if (i < 0 || i >= this.hist.length) return;
    this.hi = i;
    this.load();
  }

  /** Shows the next mode the file has. */
  nextMode() {
    if (!this.data) return;
    const modes = modesFor(this.data).map(([k]) => k);
    this.setMode(modes[(modes.indexOf(this.mode()) + 1) % modes.length]);
  }

  mode() {
    const chosen = chosenMode.get(fileKey(this.file));
    return this.data && modesFor(this.data).some(([k]) => k === chosen) ? chosen : this.data ? defaultMode(this.data) : "code";
  }

  setMode(mode) {
    chosenMode.set(fileKey(this.file), mode);
    this.paint();
  }

  /** Reads the file shown, watches it, and draws it. */
  async load({ keepScroll = false } = {}) {
    const file = this.file;
    this.there = W.places.some((p) => p.root === file.root);
    if (fileKey(file) !== this.watching) {
      this.unwatch?.();
      this.watching = fileKey(file);
      this.unwatch = watchFile(file.root, file.path, () => {
        clearTimeout(this.reloadTimer);
        this.reloadTimer = setTimeout(() => this.load({ keepScroll: true }), RELOAD_DELAY);
      });
    }
    this.paintHead();
    if (!keepScroll) this.body.replaceChildren(h("div", { class: "none" }, "Loading…"));
    try {
      const data = await readFile(file.root, file.path);
      if (file !== this.file) return;
      this.data = data;
      this.error = null;
    } catch (e) {
      if (file !== this.file) return;
      this.data = null;
      this.error = String(e);
    }
    this.paint({ keepScroll });
  }

  paint({ keepScroll = false } = {}) {
    this.paintHead();
    const scroller = this.body.querySelector(".viz, .code, .diff");
    const scroll = keepScroll && scroller ? [scroller.scrollTop, scroller.scrollLeft] : null;
    this.urls.forEach((u) => URL.revokeObjectURL(u));
    this.urls = [];
    let view;
    if (!this.data) view = h("div", { class: "none" }, this.error || "Loading…");
    else {
      const mode = this.mode();
      view = mode === "visual" ? visualView(this.data, this.urls) : mode === "diff" ? diffView(this.data) : codeView(this.data);
      loadImages(view, this);
    }
    this.body.replaceChildren(view);
    if (scroll) {
      const s = this.body.querySelector(".viz, .code, .diff");
      if (s) [s.scrollTop, s.scrollLeft] = scroll;
    }
    this.showTarget();
    refresh();
  }

  paintHead() {
    const f = this.file, kind = kindOf(f.path), data = this.data && fileKey(f) === fileKey(this.data) ? this.data : null;
    const named = fileName(f);
    const crumbs = h("div", { class: "crumbs", title: named, html: `${dir(named) ? `<span class="d">${esc(dir(named))}/</span>` : ""}<b>${esc(base(named))}</b>` });
    const stats = data && changeStats(data);
    const stat = data?.change
      ? h("span", { class: "stat" }, data.change === "added" ? h("span", { class: "st-A" }, "new ") : data.change === "deleted" ? h("span", { class: "st-D" }, "deleted ") : "",
        stats ? [h("i", {}, `+${stats.added}`), " ", stats.removed ? h("u", {}, `−${stats.removed}`) : ""] : "")
      : "";
    const modes = data ? modesFor(data) : [];
    const mode = this.mode();
    this.head.replaceChildren(
      h("button", { class: "nav", title: "Back (←)", disabled: this.hi <= 0, onclick: () => this.nav(-1) }, "‹"),
      h("button", { class: "nav", title: "Forward (→)", disabled: this.hi >= this.hist.length - 1, onclick: () => this.nav(1) }, "›"),
      icon(kind), crumbs, badgeEls(f.root), stat, h("div", { class: "spacer" }),
      modes.length > 1 ? viewSwitch(modes, mode, (k) => this.setMode(k)) : "",
      ...hooks.headButtons(this),
      h("button", { class: "chip", title: "Close (Esc)", onclick: () => closeCard(nodeOfCard(this)) }, "✕"));
  }

  /** Links in rendered Markdown: a file of the Workspace opens here, which keeps the Loose Viewer
   *  (⌘ for a new Viewer at the Home), and a link to the web in the browser, so the window never
   *  navigates away. */
  followLink(e) {
    const a = e.target.closest("a[data-href]");
    if (!a) return;
    e.preventDefault();
    const target = linkTarget(this.file.path, a.dataset.href);
    if (target.anchor) {
      const id = target.anchor.toLowerCase();
      [...this.body.querySelectorAll("h1, h2, h3, h4, h5, h6")].find((x) => x.textContent.toLowerCase().replace(/[^\w]+/g, "-").replace(/^-|-$/g, "") === id)?.scrollIntoView();
    } else if (target.path) {
      const n = nodeOfCard(this), how = newCardClick(e) ? { opener: n } : { into: n };
      resolveFile(this.file.root, linkPath(this.file, target.path)).then((file) => openFile(file, how), (err) => toast(String(err)));
    } else openLink(target.url).catch((err) => toast(String(err)));
  }

  dispose() {
    endWaits(this);
    this.unwatch?.();
    clearTimeout(this.reloadTimer);
    this.urls.forEach((u) => URL.revokeObjectURL(u));
  }
}

/** Opens `file` (`{ root, path }`) in a Viewer that isn't loose: in the Viewer of node `into`, which
 *  that keeps; on side `zone` of node `beside`; else in a new Viewer at the Home, opened from node
 *  `opener` (ADR 0018), taking Focus with `focus`. Returns the Viewer's node. */
export function openFile(file, { into = null, beside = null, zone = null, opener = null, focus = true } = {}) {
  if (beside) return addCard(new Viewer(file), { beside, zone });
  if (into) {
    into.card.open(file);
    into.card.keep();
    touch(into.id);
    return into;
  }
  return openCard(new Viewer(file), { opener, focus });
}

/** The Loose Viewer, if the window has one: its node. */
export const looseViewer = () => leaves(L.root).find((l) => l.card.loose);

/** The Viewer showing `file`, if one does: its node. */
export const viewerOf = (file) => leaves(L.root).find((l) => l.card.kind === "viewer" && fileKey(l.card.file) === fileKey(file));

/** Opens `file` only to look at it (ADR 0018): where a Viewer shows it already, else in a new Loose
 *  Viewer at the Home, opened from node `opener`, with no history; the one there was closes. `from`
 *  (a rect) makes it grow from there. Returns the Viewer's node. */
export function lookAt(file, { opener = null, from = null } = {}) {
  const shown = viewerOf(file);
  if (shown) {
    touch(shown.id);
    return shown;
  }
  const old = looseViewer(), viewer = new Viewer(file, [file], { loose: true });
  // Opened before the old one closes: at the old one's place when that's the Home, which then keeps
  // its size, and Focus never passes to the Card beside it on the way.
  const n = openCard(viewer, { opener });
  if (old) closeCard(old);
  if (from) growFrom(viewer.el, from);
  return n;
}

function growFrom(el, rect) {
  requestAnimationFrame(() => {
    const to = el.getBoundingClientRect();
    if (!to.width) return;
    el.classList.remove("born");
    el.style.transformOrigin = "0 0";
    el.style.transform = `translate(${rect.left - to.left}px, ${rect.top - to.top}px) scale(${rect.width / to.width}, ${rect.height / to.height})`;
    el.getBoundingClientRect();
    el.style.transition = "transform .24s cubic-bezier(.2,.8,.2,1)";
    el.style.transform = "none";
    el.addEventListener("transitionend", () => { el.style.transition = ""; el.style.transform = ""; }, { once: true });
  });
}

/** The path a link in `file` leads to, as `resolveFile` takes it: relative to its Place, or for a
 *  file outside the Workspace (#24), absolute. */
const linkPath = (file, path) => (isOutside(file) ? `/${path}` : path);

/** Images in rendered Markdown: read from the Workspace, since the page itself can't. */
function loadImages(view, viewer) {
  for (const img of view.querySelectorAll("img[data-src]")) {
    const target = linkTarget(viewer.file.path, img.dataset.src);
    if (!target.path) { img.replaceWith(h("span", { class: "img-alt", title: img.dataset.src }, `[${img.alt || "picture"}]`)); continue; }
    resolveFile(viewer.file.root, linkPath(viewer.file, target.path)).then((file) => readFile(file.root, file.path)).then((data) => {
      const url = imageUrl(data.bytes, target.path);
      viewer.urls.push(url);
      img.src = url;
    }).catch(() => img.replaceWith(h("span", { class: "img-alt" }, `[${img.alt || target.path}]`)));
  }
}
