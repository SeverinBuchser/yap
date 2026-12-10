// Find in a Card (⌘F): a bar floating over a Terminal, a Viewer or the History, which finds text in
// what the Card shows. Terminals are searched by xterm.js's addon; everything else is HTML, whose
// matches are highlighted without changing it (the CSS Custom Highlight API).

import { h } from "./dom.js";
import { nodeOfCard } from "./layout.js";
import { chord } from "./keys.js";
import { colorOf, terminalTheme, findingTheme } from "./theme.js";

/** The most matches the count names. */
const MAX_COUNT = 1000;
/** The most matches found in HTML, so a regex that matches every letter of a big file stays quick. */
const MAX_MATCHES = 20_000;
/** How long after a Card's content changed its matches are found again. */
const UPDATE_DELAY = 80;
/** How long the buttons stay fanned out: once the bar opened, and once the mouse left it. */
const FANNED_MS = 1800, LEFT_MS = 350;
/** How long the bar takes to close, as in style.css (`find-out`). */
const CLOSE_MS = 300;

/** What find matches, in every Card, until yap quits. */
export const options = { matchCase: false, regex: false };
const listeners = new Set();
/** Calls `fn` whenever `options` change. Returns a function that stops it. */
export function onOptions(fn) {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

/** The button that turns option `key` on and off. */
export function optionButton(key, label, title) {
  const button = h("button", { class: "tg", title, type: "button", onmousedown: (e) => e.preventDefault(), onclick: () => { options[key] = !options[key]; for (const fn of listeners) fn(); } }, label);
  button.paint = () => button.classList.toggle("on", options[key]);
  button.paint();
  return button;
}

/** A regex for `text`, as `options` say. Throws when it isn't a valid one. */
const regexOf = (text) => new RegExp(options.regex ? text : text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), options.matchCase ? "gm" : "gim");

// ---------- text in HTML ----------
/** What starts a new line of text. */
const BLOCKS = "p, li, h1, h2, h3, h4, h5, h6, td, th, tr, pre, blockquote, div, summary, details";
/** What isn't part of the text: line numbers, and the signs of a diff. */
const NO_TEXT = ".gut, td.n, td.sg";

/** The text `root` shows, and `range(from, to)`, the part of the page showing a part of it. */
export function textOf(root) {
  const shown = (el) => el.checkVisibility?.() ?? el.getClientRects().length > 0;
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, (n) =>
    n.parentElement.closest(NO_TEXT) || !shown(n.parentElement) ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT);
  const nodes = [], parts = [];
  let length = 0, last = null;
  for (let n; (n = walker.nextNode());) {
    const block = n.parentElement.closest(BLOCKS);
    if (last && block !== last) { parts.push("\n"); length++; }
    last = block;
    nodes.push({ n, from: length });
    parts.push(n.data);
    length += n.length;
  }
  /** The last node starting at or before `offset`; before it, for the end of a range. */
  const at = (offset, end) => {
    let low = 0, high = nodes.length - 1;
    while (low < high) {
      const mid = (low + high + 1) >> 1;
      if (end ? nodes[mid].from < offset : nodes[mid].from <= offset) low = mid; else high = mid - 1;
    }
    return [nodes[low].n, Math.min(nodes[low].n.length, offset - nodes[low].from)];
  };
  return {
    text: parts.join(""),
    range(from, to) {
      const range = new Range();
      range.setStart(...at(from, false));
      range.setEnd(...at(to, true));
      return range;
    },
  };
}

/** Scrolls what's inside `root` until `range` is on screen. */
export function scrollTo(range, root) {
  for (let el = range.startContainer.parentElement; el; el = el.parentElement) {
    const style = getComputedStyle(el), box = el.getBoundingClientRect(), r = range.getBoundingClientRect();
    const scrolls = (overflow) => overflow === "auto" || overflow === "scroll";
    if (scrolls(style.overflowY) && (r.top < box.top || r.bottom > box.bottom)) el.scrollTop += r.top - box.top - box.height / 2;
    if (scrolls(style.overflowX) && (r.left < box.left || r.right > box.right)) el.scrollLeft += r.left - box.left - box.width / 3;
    if (el === root) return;
  }
}

/** Highlights `ranges` under `name` (as `::highlight(name)` in style.css), over those before. */
export function highlightRanges(name, ranges, priority = 0) {
  // Older WebKit has no highlights: the match found is still selected once the bar closes.
  if (!CSS.highlights) return;
  CSS.highlights.set(name, Object.assign(new Highlight(...ranges), { priority }));
}

// ---------- the two ways to find ----------
// Each has `at` (the match you're at), `total`, `find(text)` (null finds nothing), `step(by)`,
// `rect()` (where the match is on screen), `scrollBy(px)`, `note()` and `close()`; `forward` is the
// way Enter goes, and it calls `changed()` when its matches change by themselves.

class HtmlFinder {
  forward = 1;

  constructor(card, changed) {
    Object.assign(this, { card, root: card.body, matches: [], at: -1, text: null });
    this.shown = this.state();
    this.observer = new MutationObserver(() => {
      clearTimeout(this.timer);
      this.timer = setTimeout(() => { this.update(); changed(); }, UPDATE_DELAY);
    });
    this.observer.observe(this.root, { childList: true, subtree: true, attributes: true, attributeFilter: ["open"] });
  }

  get total() { return this.matches.length; }
  /** What the Card shows: another file or mode is another text. */
  state() { return JSON.stringify(this.card.saved()); }

  collect() {
    this.matches = [];
    if (!this.text) return;
    const regex = regexOf(this.text), page = textOf(this.root);
    for (const m of page.text.matchAll(regex)) {
      if (!m[0]) continue;
      this.matches.push({ from: m.index, to: m.index + m[0].length, page });
      if (this.matches.length >= MAX_MATCHES) return;
    }
  }

  range(i) {
    const m = this.matches[i];
    return m && (m.range ??= m.page.range(m.from, m.to));
  }

  /** The first match below where the Card is scrolled to, else the first one. */
  firstInView() {
    const top = this.root.getBoundingClientRect().top;
    const i = this.matches.findIndex((_, k) => this.range(k).getBoundingClientRect().top >= top);
    return this.total ? Math.max(0, i) : -1;
  }

  find(text) {
    this.text = text;
    this.collect();
    this.at = this.firstInView();
    this.shown = this.state();
    this.mark();
    if (this.total) scrollTo(this.range(this.at), this.root);
  }

  update() {
    const before = this.at, state = this.state();
    this.collect();
    this.at = state === this.shown && before >= 0 ? Math.min(before, this.total - 1) : this.firstInView();
    this.shown = state;
    this.mark();
  }

  step(by) {
    this.at = (this.at + by + this.total) % this.total;
    this.mark();
    scrollTo(this.range(this.at), this.root);
  }

  mark() {
    const from = Math.max(0, this.at - MAX_COUNT / 2);
    highlightRanges("find", this.matches.slice(from, from + MAX_COUNT).map((_, i) => this.range(from + i)));
    highlightRanges("find-on", this.total ? [this.range(this.at)] : [], 1);
  }

  rect() { return this.range(this.at)?.getBoundingClientRect(); }

  scrollBy(px) {
    for (let el = this.range(this.at).startContainer.parentElement; el; el = el.parentElement) {
      if (["auto", "scroll"].includes(getComputedStyle(el).overflowY) && el.scrollHeight > el.clientHeight) { el.scrollTop += px; return; }
      if (el === this.root) return;
    }
  }

  note() { return ""; }

  close(focus) {
    this.observer.disconnect();
    clearTimeout(this.timer);
    CSS.highlights?.delete("find");
    CSS.highlights?.delete("find-on");
    const range = focus && this.range(this.at);
    if (!range) return;
    getSelection().removeAllRanges();
    getSelection().addRange(range);
  }
}

class TerminalFinder {
  forward = -1;

  constructor(card, changed) {
    const { term, search } = card.finding;
    Object.assign(this, { card, term, search, text: null, at: -1, total: 0 });
    // The match you're at is selected: the selection looks like one meanwhile.
    card.finding.finder = this;
    term.options.theme = findingTheme();
    this.listening = [
      search.onDidChangeResults(({ resultIndex, resultCount }) => { this.at = resultIndex; this.total = resultCount; changed(); }),
      // Another screen is another text.
      term.buffer.onBufferChange(() => { if (this.text) this.find(this.text); changed(); }),
    ];
  }

  settings() {
    return {
      regex: options.regex, caseSensitive: options.matchCase,
      decorations: {
        matchBackground: colorOf("findMatch"), matchOverviewRuler: colorOf("findMatch"),
        activeMatchBackground: colorOf("warning"), activeMatchColorOverviewRuler: colorOf("warning"),
      },
    };
  }

  find(text) {
    this.text = text;
    // From the newest: the addon goes on from what's selected.
    this.term.clearSelection();
    this.search.clearDecorations();
    this.at = -1;
    this.total = 0;
    if (text) this.search.findPrevious(text, this.settings());
  }

  step(by) {
    if (by < 0) this.search.findPrevious(this.text, this.settings());
    else this.search.findNext(this.text, this.settings());
  }

  rect() {
    const found = this.term.getSelectionPosition();
    if (!found) return null;
    const box = this.term.element.querySelector(".xterm-screen").getBoundingClientRect();
    const width = box.width / this.term.cols, height = box.height / this.term.rows;
    const columns = (found.end.y === found.start.y ? found.end.x : this.term.cols) - found.start.x;
    return new DOMRect(box.left + found.start.x * width, box.top + (found.start.y - this.term.buffer.active.viewportY) * height, columns * width, height);
  }

  scrollBy(px) {
    const height = this.term.element.querySelector(".xterm-screen").getBoundingClientRect().height / this.term.rows;
    this.term.scrollLines(Math.floor(px / height));
  }

  /** Programs on the alternate screen keep what scrolled off it to themselves. */
  note() {
    if (this.term.buffer.active.type !== "alternate") return "";
    return this.card.running?.name === "claude" ? "Only what's on screen. Ctrl+O, then / finds in the whole conversation" : "Only what's on screen";
  }

  close(focus) {
    for (const x of this.listening) x.dispose();
    const found = this.term.hasSelection();
    this.search.clearDecorations();
    // The addon may still be about to find again after new output. With nothing to find it'd drop
    // the selection, so it's left with the match, no longer highlighted.
    if (found && this.text) this.search.findPrevious(this.text, { ...this.settings(), decorations: undefined, incremental: true }, { noScroll: true });
    this.card.finding.finder = null;
    this.term.options.theme = terminalTheme();
    if (focus) this.term.focus();
  }
}

// ---------- the bar ----------
/** The find bar, while it's open: its Card, how it finds, and its elements. */
let F = null;
/** What was last looked for in each Card. */
const lastText = new WeakMap();

/** The text selected in `card`, if it's on one line, else "". */
export function selectedText(card) {
  const selection = getSelection();
  const text = card.kind === "terminal" ? card.finding.term.getSelection() : card.el.contains(selection.anchorNode) ? selection.toString() : "";
  return /[\r\n]/.test(text.trim()) ? "" : text.trim();
}

/** Opens the find bar in `card`, or selects its text when it's open there. */
export function openFind(card) {
  if (F?.card === card) { F.input.focus(); F.input.select(); return; }
  if (!(card.findable?.() ?? true)) return;
  const text = selectedText(card) || lastText.get(card) || "";
  closeFind({ focus: false });
  const input = h("input", { placeholder: "Find", value: text, spellcheck: "false", autocorrect: "off", autocapitalize: "off" });
  const count = h("span", { class: "count" }), note = h("div", { class: "note" });
  const button = (label, title, onclick) => h("button", { class: "fb", title, type: "button", onmousedown: (e) => e.preventDefault(), onclick }, label);
  const toggles = [optionButton("matchCase", "Aa", "Match case"), optionButton("regex", ".*", "Regex")];
  const buttons = [...toggles, button("↑", "The match above", () => step(-1)), button("↓", "The match below", () => step(1)), button("✕", "Close (Esc)", () => closeFind())];
  buttons.forEach((b, i) => b.style.setProperty("--i", i));
  const bar = h("div", { class: "find opening" }, h("div", { class: "frow" }, input, count, h("span", { class: "more" }, "⋯")), buttons, note);
  bar.style.top = `${card.el.querySelector(".head").offsetHeight + 8}px`;
  card.el.append(bar);
  F = { card, bar, input, count, note, toggles };
  F.finder = card.kind === "terminal" ? new TerminalFinder(card, paint) : new HtmlFinder(card, paint);
  F.unlisten = onOptions(() => { for (const t of toggles) t.paint(); find(); });
  input.addEventListener("input", find);
  fanOut(bar);
  input.focus();
  input.select();
  find();
}

/** Fans the bar's buttons out, then folds them until you hover it. */
function fanOut(bar) {
  let timer = 0;
  const fan = () => { clearTimeout(timer); bar.classList.add("fanned"); };
  const foldIn = (ms) => { clearTimeout(timer); timer = setTimeout(() => bar.classList.remove("fanned"), ms); };
  bar.addEventListener("mouseenter", fan);
  bar.addEventListener("mouseleave", () => foldIn(LEFT_MS));
  // Once it's drawn folded, so it's seen fanning out.
  requestAnimationFrame(() => requestAnimationFrame(() => { fan(); foldIn(FANNED_MS); }));
}

/** Closes the find bar. Unless `focus` is false, you stay at the match, selected, in the Card. */
export function closeFind({ focus = true } = {}) {
  if (!F) return;
  const { bar, finder, unlisten } = F;
  F = null;
  unlisten();
  bar.classList.remove("fanned");
  if (focus) {
    bar.classList.replace("opening", "closing");
    bar.querySelector("input").blur();
    setTimeout(() => bar.remove(), CLOSE_MS);
  } else bar.remove();
  finder.close(focus);
}

/** Closes the find bar if its Card was closed. */
export function checkFind() {
  if (F && !nodeOfCard(F.card)) closeFind({ focus: false });
}

/** Finds what's typed. */
function find() {
  const text = F.input.value;
  lastText.set(F.card, text);
  F.bad = false;
  try {
    regexOf(text);
  } catch {
    F.bad = true;
  }
  F.finder.find(text && !F.bad ? text : null);
  paint();
  uncover();
}

/** Goes to another match: the one below (`1`) or above (`-1`). */
function step(by) {
  if (!F?.finder.total) return;
  F.finder.step(by);
  paint();
  uncover();
  // The count rolls the way you went, and the match pops once it's drawn there.
  F.count.animate([{ transform: `translateY(${by * 8}px)`, opacity: 0 }, { transform: "none", opacity: 1 }], { duration: 220, easing: "cubic-bezier(.34,1.56,.64,1)" });
  requestAnimationFrame(() => requestAnimationFrame(pop));
}

/** Scrolls a match that's under the bar out from under it. */
function uncover() {
  const r = F.finder.total ? F.finder.rect() : null;
  if (!r) return;
  const b = F.bar.querySelector(".frow").getBoundingClientRect();
  if (r.right > b.left && r.left < b.right && r.bottom > b.top && r.top < b.bottom) F.finder.scrollBy(r.top - b.bottom - 8);
}

/** Makes the match pop. */
function pop() {
  const r = F?.finder.rect();
  if (!r) return;
  const el = h("div", { class: "ping", style: `left:${r.left - 3}px; top:${r.top - 2}px; width:${r.width + 6}px; height:${r.height + 4}px` });
  el.addEventListener("animationend", () => el.remove());
  document.body.append(el);
}

function paint() {
  // The finder can report before it's all there.
  if (!F?.finder) return;
  const { at, total } = F.finder, typed = F.input.value !== "";
  F.bar.classList.toggle("bad", F.bad);
  F.bar.classList.toggle("no", typed && !total);
  const of = total > MAX_COUNT ? `${MAX_COUNT}+` : total;
  F.count.textContent = !typed ? "" : F.bad ? "Invalid" : !total ? "No results" : at < 0 || at >= MAX_COUNT ? of : `${at + 1}/${of}`;
  F.note.textContent = F.finder.note();
}

/** The keys find takes before anything else. Returns whether it did: `e` goes no further. */
export function findKey(e) {
  if (!F) return false;
  const k = chord(e);
  const inField = e.target === F.input;
  const enter = inField && e.key === "Enter" && !e.isComposing;
  if (enter || (k.cmd && k.key === "g")) step((enter ? e.shiftKey : k.shift) ? -F.finder.forward : F.finder.forward);
  else if (inField && e.key === "Escape") closeFind();
  else return false;
  return true;
}
