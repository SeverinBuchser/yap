// A Viewer: a Card showing one file of a Project, in its modes (rendered, source, Change), with
// its own history, a prompt bar for the Session, and a reload whenever the file changes on disk.

import { h, esc, base, dir, toast } from "./dom.js";
import { readFile, watchFile } from "./backend.js";
import { kindOf, icon, modesFor, defaultMode, visualView, codeView, diffView, changeStats, linkTarget, imageUrl } from "./render.js";
import { addCard, closeCard, focusedViewer, nodeOfCard, touch, refresh } from "./layout.js";
import { viewSwitch } from "./icons.js";

/** What main.js provides: the buttons for a Card's top bar (`headButtons(card)`), the Terminal to
 *  send prompts to (`terminal()`, the one used last), and `replaceWith(node, what)`, which puts a
 *  new Card for `what` (`{ file }` or `{ view, root }`) in node's place. */
export const hooks = { headButtons: () => [], terminal: () => null, replaceWith: () => {} };

/** The mode chosen for each file, so it stays when the file comes back. */
const chosenMode = new Map();
const fileKey = (file) => `${file.root}\n${file.path}`;
/** How long a Viewer waits after a change on disk before reloading: one save can report several
 *  times. */
const RELOAD_DELAY = 120;

export class Viewer {
  kind = "viewer";

  /** A Viewer of `file` (`{ root, path }`). */
  constructor(file) {
    this.hist = [file];
    this.hi = 0;
    this.urls = [];
    this.head = h("div", { class: "toolbar head" });
    this.body = h("div", { class: "grow body" });
    this.composer = composer(this);
    this.el = h("div", { class: "card viewer" }, this.head, this.body, this.composer);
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
  /** The root of the Project the file is in. */
  root() {
    return Promise.resolve(this.file.root);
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
    return base(this.file.path);
  }
  title() {
    return this.file.path;
  }
  iconEl() {
    return icon(kindOf(this.file.path));
  }

  /** Shows `file` here, after the ones before it in the history. */
  open(file) {
    if (fileKey(this.file) === fileKey(file)) return;
    this.hist = [...this.hist.slice(0, this.hi + 1), file];
    this.hi = this.hist.length - 1;
    this.load();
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
    refresh();
  }

  paintHead() {
    const f = this.file, kind = kindOf(f.path), data = this.data && fileKey(f) === fileKey(this.data) ? this.data : null;
    const crumbs = h("div", { class: "crumbs", title: f.path, html: `${dir(f.path) ? `<span class="d">${esc(dir(f.path))}/</span>` : ""}<b>${esc(base(f.path))}</b>` });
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
      icon(kind), crumbs, stat, h("div", { class: "spacer" }),
      modes.length > 1 ? viewSwitch(modes, mode, (k) => this.setMode(k)) : "",
      ...hooks.headButtons(this),
      h("button", { class: "chip", title: "Close (Esc)", onclick: () => closeCard(nodeOfCard(this)) }, "✕"));
  }

  /** Links in rendered Markdown: a file of the Project opens here (⌘ for a new Viewer), anything
   *  else isn't followed, so the window never navigates away. */
  followLink(e) {
    const a = e.target.closest("a[data-href]");
    if (!a) return;
    e.preventDefault();
    const target = linkTarget(this.file.path, a.dataset.href);
    if (target.anchor) {
      const id = target.anchor.toLowerCase();
      [...this.body.querySelectorAll("h1, h2, h3, h4, h5, h6")].find((x) => x.textContent.toLowerCase().replace(/[^\w]+/g, "-").replace(/^-|-$/g, "") === id)?.scrollIntoView();
    } else if (target.path) openFile({ root: this.file.root, path: target.path }, { into: e.metaKey ? null : nodeOfCard(this), newCard: e.metaKey });
    else toast("Links to the web don't open from yap yet");
  }

  dispose() {
    this.unwatch?.();
    clearTimeout(this.reloadTimer);
    this.urls.forEach((u) => URL.revokeObjectURL(u));
  }
}

/** Opens `file` (`{ root, path }`): in the Viewer of node `into`, else in the Viewer used last,
 *  else in a new Viewer. `newCard` always makes a new one, `beside` and `zone` put it on a side of
 *  that node, and `from` (a rect) makes it grow from there. Returns the Viewer's node. */
export function openFile(file, { into = null, newCard = false, beside = null, zone = null, from = null } = {}) {
  if (beside) return addCard(new Viewer(file), { beside, zone });
  const n = newCard ? null : into || focusedViewer();
  if (n) {
    n.card.open(file);
    touch(n.id);
    return n;
  }
  const added = addCard(new Viewer(file));
  if (from) growFrom(added.card.el, from);
  return added;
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

/** Images in rendered Markdown: read from the Project, since the page itself can't. */
function loadImages(view, viewer) {
  for (const img of view.querySelectorAll("img[data-src]")) {
    const target = linkTarget(viewer.file.path, img.dataset.src);
    if (!target.path) { img.replaceWith(h("span", { class: "img-alt", title: img.dataset.src }, `[${img.alt || "picture"}]`)); continue; }
    readFile(viewer.file.root, target.path).then((data) => {
      const url = imageUrl(data.bytes, target.path);
      viewer.urls.push(url);
      img.src = url;
    }).catch(() => img.replaceWith(h("span", { class: "img-alt" }, `[${img.alt || target.path}]`)));
  }
}

// ---------- the prompt bar, and references to what you select ----------
/** References waiting to go to the Session with the next prompt: `{ chip, text }`. */
const references = [];
const composers = new Set();

/** The prompt bar of a Card (`viewer`, any Card with an `el`): what's typed there goes to the
 *  Terminal used last, after the references waiting. */
export function composer(viewer) {
  const refs = h("span", { class: "refs" });
  const input = h("input", { placeholder: placeholderOf(viewer) });
  input.addEventListener("keydown", (e) => {
    if (e.key !== "Enter" || (!input.value.trim() && !references.length)) return;
    const terminal = hooks.terminal();
    if (!terminal) return;
    const text = [...references.map((r) => r.text), input.value.trim()].filter(Boolean).join(" ");
    terminal.sendPrompt(text);
    references.length = 0;
    input.value = "";
    paintReferences();
    toast("Sent to Claude");
  });
  const el = h("div", { class: "composer" }, h("span", { class: "m" }, "›"), refs, input, h("span", { class: "kbd" }, "⏎"));
  composers.add({ refs, input, viewer });
  return el;
}

/** What a prompt bar says while it's empty. */
const placeholderOf = (card) => (card.kind === "viewer" ? "Message Claude without leaving the file  (select text to reference it)" : "Message Claude  (Ask Claude references a commit)");

/** Adds a reference for the next prompt: `chip` is what the prompt bars show, `text` what's sent. */
export function addReference(chip, text) {
  references.push({ chip, text });
  paintReferences();
  toast(`Added ${chip} to the prompt`);
}

function paintReferences() {
  for (const c of composers) {
    if (!c.viewer.el.isConnected) { composers.delete(c); continue; }
    c.refs.replaceChildren(...references.map((r, i) => h("span", { class: "ref" }, r.chip, h("button", { title: "Remove", onclick: () => { references.splice(i, 1); paintReferences(); } }, "×"))));
    c.input.placeholder = references.length ? "What about it?  ⏎ sends to Claude" : placeholderOf(c.viewer);
  }
}

let pending = null;
/** After a selection in a Viewer, offers to reference it: lines of the source as `@path#L3-5`,
 *  anything else as the path and the quoted text. */
function offerReference(e, viewer) {
  const ask = document.getElementById("ask");
  const selection = getSelection();
  const text = selection.toString().trim();
  if (!text || !viewer.body.contains(selection.anchorNode)) return;
  const path = viewer.file.path;
  const source = selection.anchorNode.parentElement?.closest("pre.hl");
  if (source) {
    const lineOf = (node, offset) => { const r = document.createRange(); r.setStart(source, 0); r.setEnd(node, offset); return r.toString().split("\n").length; };
    const [a, b] = [lineOf(selection.anchorNode, selection.anchorOffset), lineOf(selection.focusNode, selection.focusOffset)].sort((x, y) => x - y);
    const lines = `L${a}${b > a ? `-${b}` : ""}`;
    pending = { chip: `@${base(path)}#${lines}`, text: `@${path}#${lines}` };
  } else {
    const quote = text.replace(/\s+/g, " ");
    pending = { chip: `@${base(path)} “${quote.length > 26 ? quote.slice(0, 26) + "…" : quote}”`, text: `@${path} ("${quote}")` };
  }
  pending.viewer = viewer;
  ask.style.left = e.clientX + "px";
  ask.style.top = e.clientY - 10 + "px";
  ask.style.display = "flex";
}

/** Wires the bubble that offers a reference (in index.html). */
export function wireReferences() {
  const ask = document.getElementById("ask");
  const add = (focus) => {
    ask.style.display = "none";
    if (!pending) return;
    references.push({ chip: pending.chip, text: pending.text });
    toast(`Added ${pending.chip.split(" ")[0]} to the prompt`);
    const viewer = pending.viewer;
    pending = null;
    paintReferences();
    if (focus) [...composers].find((c) => c.viewer === viewer)?.input.focus();
  };
  document.getElementById("askBtn").onclick = () => add(true);
  document.getElementById("refBtn").onclick = () => add(false);
  addEventListener("mousedown", (e) => { if (!e.target.closest?.("#ask")) ask.style.display = "none"; });
}
