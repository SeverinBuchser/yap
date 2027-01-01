// The prompt bar at the foot of a Viewer or of a Plugin's Card that has one, the History's among
// them (ADR 0016): it shows where Prompts go, the Target or a new Terminal right or below its Card,
// picked in a select (⌘⏎), and sends a Prompt there with the references waiting. While an Agent
// waits on its Card (`yap … --wait`), it's a reply bar instead: who waits and why, a text field,
// and Done.

import { h, base, toast } from "./dom.js";
import { sendPrompt, sessionDir, replyWait, closeWait, referencePaths } from "./backend.js";
import { stateDot, stateTitle } from "./terminal.js";
import { refresh, nodeOfCard } from "./layout.js";
import { W, badgeText } from "./workspace.js";
import { chord, keys } from "./keys.js";
import { CHEVRON } from "./icons.js";
import { picture, fanPreview, fanPreviewEnd } from "./drop.js";

/** What main.js provides: the Target (`target()`), every Terminal (`terminals()`), the Terminal
 *  with a Session id (`terminalById(id)`), `pick(terminal)` to make one the Target,
 *  `show(terminal)` to bring it into view, and `newTerminal(card, zone, prompt)`, which opens a
 *  Terminal on side `zone` of `card` starting the Agent with `prompt`. */
export const barHooks = { target: () => null, terminals: () => [], terminalById: () => null, pick: () => {}, show: () => {}, newTerminal: () => {} };

/** References waiting to go with the next Prompt or Reply: `{ chip, file, say, ref, at }`. `file` is
 *  the `{ root, path }` it's about, if any. Given its path as the Agent can open it, `say(path)` is
 *  what a Prompt says, and `ref(path)` what a Reply carries (`{ path, lines }`, `{ path, quote }`,
 *  `{ commit }`, `{ plugin, data }`). `at` is when it was added: a Reply carries those added while its Agent waits. */
const references = [];
/** Every prompt bar, with its Card. */
const bars = new Set();
/** The side of its Card a prompt bar's Prompt starts a new Terminal on ("right", "bottom"), when
 *  that was picked in the select over the Target; null sends to the Target. */
let fresh = null;
/** Where ⏎ sends: `{ zone }`, a new Terminal on that side of the bar's Card, when that's picked or
 *  no Terminal is open; else `{ terminal }`, the Target. */
function aim() {
  const terminal = barHooks.target();
  return fresh || !terminal ? { zone: fresh ?? "right" } : { terminal };
}

/** The prompt bar of `card` (a Viewer, or a Plugin's Card). */
export function promptBar(card) {
  card.waits ??= [];
  const bar = { card };
  bar.refs = h("span", { class: "refs" });
  bar.input = h("input");
  bar.input.addEventListener("keydown", (e) => {
    // Esc leaves the bar: the keys go back to its Card.
    if (e.key === "Escape" && !select) {
      e.preventDefault();
      e.stopPropagation();
      bar.input.blur();
      card.focus?.();
      return;
    }
    if (e.key !== "Enter") return;
    e.preventDefault();
    if (card.waits.length) reply(bar, false);
    else if (chord(e).cmd) openSelect(bar, true);
    else send(bar);
  });
  bar.lead = h("span", { class: "lead" });
  bar.tail = h("span", { class: "tail" });
  bar.el = h("div", { class: "composer" }, bar.lead, h("span", { class: "m" }, "›"), bar.refs, bar.input, bar.tail);
  bars.add(bar);
  paintBar(bar);
  return bar.el;
}

/** The path of each of `list`'s files (null without one), as the Agent `to` can open it. */
async function pathsOf(list, to) {
  const files = list.filter((r) => r.file);
  const paths = await referencePaths(files.map((r) => r.file), to);
  return list.map((r) => (r.file ? paths[files.indexOf(r)] : null));
}

/** Whether there's anything in `bar` to send. */
const hasPrompt = (bar) => references.length > 0 || bar.input.value.trim() !== "";

/** The text a Prompt to the Agent `to` sends: the references waiting, then what's typed. */
async function promptText(bar, to) {
  const list = [...references], typed = bar.input.value.trim();
  const paths = await pathsOf(list, to);
  return [...list.map((r, i) => r.say(paths[i])), typed].filter(Boolean).join(" ");
}

/** Sends what's in `bar` where ⏎ aims: to the Target, through the core, which decides where it goes
 *  (#3, #4), or to a new Terminal. When nothing was sent, the Prompt and its references stay. */
async function send(bar) {
  if (!hasPrompt(bar)) return;
  const { terminal: target, zone } = aim();
  if (zone) { sendToNew(bar, zone); return; }
  if (target.id == null) { toast("The Terminal is still starting"); return; }
  let sent;
  try {
    sent = await sendPrompt(target.id, await promptText(bar, { session: target.id }));
  } catch (e) {
    toast(String(e));
    return;
  }
  const said = {
    sent: `Sent to ${sent.name}`,
    started: `Started ${sent.name} with your prompt`,
    queued: `Queued: it goes once ${sent.name} is done`,
    typing: `You're typing in ${sent.name}: nothing sent`,
    no_integration: `${sent.name} has no shell integration: nothing sent`,
  }[sent.kind];
  toast(said || sent.kind);
  if (!["sent", "started", "queued"].includes(sent.kind)) return;
  // A Prompt sent from the Loose Viewer keeps it (ADR 0018).
  bar.card.keep?.();
  clear(bar);
}

/** Opens a new Terminal on side `zone` of the bar's Card, starting the Agent with the Prompt. */
async function sendToNew(bar, zone) {
  if (!hasPrompt(bar)) return;
  bar.card.keep?.();
  barHooks.newTerminal(bar.card, zone, await promptText(bar, { fresh: true }));
  toast(`Starting ${W.agent} in a new Terminal`);
  // The new Terminal is the one used last: it's the Target from now on.
  fresh = null;
  clear(bar);
}

function clear(bar) {
  references.length = 0;
  bar.input.value = "";
  paintBars();
}

/** The references added while `wait` waited: the ones its Reply carries. */
const referencesOf = (wait) => references.filter((r) => r.at >= wait.since);

/** Answers the first Agent waiting on the bar's Card: with what's typed and the references added
 *  while it waited (⏎), or Done. */
async function reply(bar, done) {
  const wait = bar.card.waits[0];
  if (!wait) return;
  const text = done ? null : bar.input.value.trim();
  const sent = done ? [] : referencesOf(wait);
  if (!done && !text && !sent.length) return;
  try {
    const paths = await pathsOf(sent, { session: wait.terminal });
    await replyWait(wait.id, text, sent.map((r, i) => r.ref(paths[i])));
    toast(`Replied to ${waiterName(wait)}`);
  } catch (e) {
    // The only refusal is that no Agent waits any more: the wait goes either way.
    toast(String(e));
  }
  bar.card.waits.shift();
  if (!done) {
    for (const r of sent) references.splice(references.indexOf(r), 1);
    bar.input.value = "";
  }
  refresh();
}

/** Adds an Agent's wait to `card`: its bar becomes a reply bar until you answer. */
export function addWait(card, wait) {
  card.waits ??= [];
  card.waits.push({ ...wait, since: Date.now() });
  refresh();
}

/** Ends every wait on `card`, which is closing: each Agent hears `Closed: …`. */
export function endWaits(card) {
  for (const wait of card.waits ?? []) closeWait(wait.id).catch((e) => console.error("yap:", e));
  card.waits = [];
}

/** The mark on a Card's tab while an Agent waits on it. */
export const waitBadge = (card) => (card.waits?.length ? h("span", { class: "badge wait", title: "An Agent waits for your Reply" }, "reply") : "");

/** Who waits, as the reply bar names them: the Agent and its Terminal. */
function waiterName(wait) {
  const terminal = wait.terminal != null ? barHooks.terminalById(wait.terminal) : null;
  return terminal ? terminal.label() : "An Agent";
}

/** Adds a reference for the next Prompt or Reply (see `references`). */
export function addReference(reference) {
  references.push({ ...reference, at: Date.now() });
  paintBars();
  toast(`Added ${reference.chip.split(" ")[0]} to the prompt`);
}

/** Puts the cursor in `card`'s bar. Returns whether it has one. */
export function focusBar(card) {
  const bar = [...bars].find((b) => b.card === card && b.el.isConnected);
  bar?.input.focus();
  return !!bar;
}

/** Repaints every prompt bar: its Target, references and mode. */
export function paintBars() {
  for (const bar of bars) {
    if (!bar.card.el.isConnected && bar.painted) { bars.delete(bar); continue; }
    paintBar(bar);
    bar.painted = true;
  }
}

function paintBar(bar) {
  const { card } = bar;
  bar.refs.replaceChildren(...references.map((r, i) => h("span", { class: "ref" }, r.chip, h("button", { title: "Remove", onclick: () => { references.splice(i, 1); paintBars(); } }, "×"))));
  const wait = card.waits[0];
  bar.el.classList.toggle("replying", !!wait);
  if (wait) {
    const terminal = wait.terminal != null ? barHooks.terminalById(wait.terminal) : null;
    bar.lead.replaceChildren(h("button", {
      class: "who", title: terminal ? "Show its Terminal" : "",
      onclick: () => terminal && barHooks.show(terminal),
    }, terminal ? `${terminal.label()} in Terminal ${terminal.id}` : "An Agent"), wait.message ? h("span", { class: "ask" }, wait.message) : "");
    bar.input.placeholder = referencesOf(wait).length ? "Your Reply, with the references  ⏎" : "Reply  ⏎";
    bar.tail.replaceChildren(
      card.waits.length > 1 ? h("span", { class: "more" }, `${card.waits.length - 1} more waiting`) : "",
      h("button", { class: "chip mini done", title: "Done: reply with nothing to add", onclick: () => reply(bar, true) }, "Done"));
    return;
  }
  const { terminal, zone } = aim();
  // A new Terminal shows only its picture: the select names it.
  const where = terminal ? "Where Prompts go" : `Prompts go to a ${NEW[zone].charAt(0).toLowerCase()}${NEW[zone].slice(1)}`;
  bar.lead.replaceChildren(h("button", { class: "target", title: `${where}: click to pick another (${keys("⌘⏎")})`, onclick: () => openSelect(bar) },
    terminal ? [stateDot(terminal.overview.state, stateTitle(terminal)), terminal.label(), W.name ? h("span", { class: "d" }, ` · ${W.name}`) : ""] : picture(zone),
    h("span", { class: "chev", html: CHEVRON })));
  bar.input.placeholder = placeholder(terminal, card, references.length > 0);
  bar.tail.replaceChildren(h("span", { class: "kbd" }, "⏎"));
}

/** What the select calls a new Terminal on each side. */
const NEW = { right: "New Terminal right", bottom: "New Terminal below" };

/** What ⏎ does with the Target, in a few words: nothing to say for a new Terminal, which the
 *  Target's pill already names. */
function hintFor(target) {
  const running = target?.running;
  if (!target) return "";
  if (!running) return "Message the Terminal";
  if (running.kind === "agent") return `Message ${running.name}`;
  if (running.kind === "prompt") return `Start ${W.agent}`;
  if (running.kind === "program") return `Queue for ${W.agent} once ${running.name} ends`;
  return `${running.name} has no shell integration: start ${W.agent} yourself`;
}

function placeholder(target, card, withRefs) {
  const hint = hintFor(target);
  if (withRefs) return hint ? `What about it?  ⏎ ${hint.charAt(0).toLowerCase()}${hint.slice(1)}` : "What about it?";
  if (!hint) return card.kind === "viewer" ? "Select text to reference it" : "";
  return `${hint}…`;
}

// ---------- the select over the Target ----------
/** The select while it's open: `{ el, bar, rows, at }`, `at` being the row marked (-1 for none). */
let select = null;
function closeSelect() {
  if (!select) return;
  select.el.remove();
  select.bar.lead.querySelector(".target")?.classList.remove("on");
  select = null;
  fanPreviewEnd();
  aimAt(null);
}
addEventListener("mousedown", (e) => { if (select && !e.target.closest?.(".tsel, .composer .target")) closeSelect(); }, true);
addEventListener("keydown", (e) => {
  if (!select) return;
  const { at, rows, bar } = select;
  const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
  if (step) mark(at < 0 ? (step > 0 ? 0 : rows.length - 1) : at + step);
  else if (e.key === "Enter" && at >= 0) rows[at].pick();
  else if (e.key === "Escape") { closeSelect(); bar.input.focus(); }
  else return;
  e.preventDefault();
  // Not only further on: main.js's keys also listen on the window, and would close the Card with Esc.
  e.stopImmediatePropagation();
}, true);

/** Marks row `i` (wrapping round), and shows what it's about: where a new Terminal would go, or the
 *  Terminal's Card. */
function mark(i) {
  const { rows, bar } = select;
  select.at = (i + rows.length) % rows.length;
  rows.forEach((r, j) => r.el.classList.toggle("sel", j === select.at));
  const { zone, terminal } = rows[select.at];
  if (zone) fanPreview(bar.card, zone, { kind: "terminal", label: "Terminal" });
  else fanPreviewEnd();
  aimAt(terminal ?? null);
  // On a Terminal, the select turns to glass but that row, so its Card shows through.
  select.el.classList.toggle("fading", !!terminal);
}

/** Outlines `terminal`'s Card (none with null): the one a row of the select is about. A Card on a
 *  tab that isn't shown takes the place of the one that is, for as long, and its tab lights up:
 *  the others in that place hide, a Plugin's page with them. */
function aimAt(terminal) {
  document.querySelectorAll("#tree .aimed, #tree .unaimed").forEach((el) => el.classList.remove("aimed", "unaimed"));
  const n = terminal && nodeOfCard(terminal);
  if (!n) { outline(null); return; }
  document.querySelectorAll(`#tree :is(.card, .tab)[data-l="${n.id}"]`).forEach((el) => el.classList.add("aimed"));
  // The tab strip shown for its place, if it's in one: a Stack, or a Split too small for its Cards.
  const tabs = [...document.querySelectorAll(`#tree .tab[data-l="${n.id}"]`)].find((tab) => tab.getClientRects().length)?.parentElement;
  tabs?.parentElement.querySelectorAll(`.card:not([data-l="${n.id}"])`).forEach((card) => card.classList.add("unaimed"));
  outline(document.querySelector(`#tree .card[data-l="${n.id}"]`)?.getBoundingClientRect() ?? null);
}

/** The outline round the Card a row of the select is about: one, which glides from Card to Card
 *  as the rows are marked, so you see where the next one is from the last. */
let aimLine = null;
/** Puts the outline on `rect` (fading it in where it lands if it wasn't out), or fades it out with null. */
function outline(rect) {
  if (!rect) { aimLine?.classList.remove("in"); return; }
  const fresh = !aimLine?.classList.contains("in");
  aimLine ??= document.body.appendChild(h("div", { class: "aimline" }));
  const place = () => Object.assign(aimLine.style, { left: `${rect.left}px`, top: `${rect.top}px`, width: `${rect.width}px`, height: `${rect.height}px` });
  if (fresh) {
    // It appears where it lands rather than gliding in from where it last was.
    aimLine.classList.add("still");
    place();
    aimLine.getBoundingClientRect();
    aimLine.classList.remove("still");
  } else place();
  aimLine.classList.add("in");
}

/** The last two parts of `dir`: enough to tell projects apart. */
const shortDir = (dir) => dir.split("/").filter(Boolean).slice(-2).join("/");
/** What a Terminal's row says, on one line: the title its Program set (else its name), then muted
 *  its folder (`dir`, a span filled in once the core says), its name if the title took its place,
 *  and its number. */
function terminalText(t, dir) {
  const own = t.ownTitle();
  return h("span", { class: "nm" }, own || t.label(), h("span", { class: "d" }, "  ", dir, ` · ${own ? `${t.label()} · ` : ""}Terminal ${t.id}`));
}

/** Opens the select over `bar`'s Target, or closes it if it's open: every Terminal, with its
 *  folder once the core says, then a new one right or below the bar's Card. Picking one is where ⏎
 *  sends. With `keyboard`, the arrows start from what's picked now. */
function openSelect(bar, keyboard = false) {
  const anchor = bar.lead.querySelector(".target");
  if (!anchor) return;
  if (select?.bar === bar) { closeSelect(); return; }
  closeSelect();
  const aimed = aim();
  const done = () => { closeSelect(); paintBars(); bar.input.focus(); };
  const rows = [
    ...barHooks.terminals().map((t) => {
      const dir = h("span");
      // Where its Program is now, not where it started.
      if (t.id != null) sessionDir(t.id).then((d) => { dir.textContent = d ? shortDir(d) : ""; }).catch(() => {});
      return {
        terminal: t, on: t === aimed.terminal,
        label: [stateDot(t.overview.state, stateTitle(t)), terminalText(t, dir)],
        pick: () => { fresh = null; barHooks.pick(t); done(); },
      };
    }),
    ...Object.entries(NEW).map(([zone, name]) => ({
      zone, on: zone === aimed.zone,
      label: [picture(zone), h("span", { class: "nm" }, name)],
      pick: () => { fresh = zone; done(); },
    })),
  ];
  const head = (text) => h("div", { class: "hd" }, text);
  const row = (r, i) => (r.el = h("button", { class: "row" + (r.on ? " on" : ""), tabindex: -1,
    onclick: r.pick, onmousemove: () => { if (select?.at !== i) mark(i); } },
  h("span", { class: "ck" }, r.on ? "✓" : ""), ...r.label));
  const terminals = rows.filter((r) => !r.zone);
  const el = h("div", { class: "tsel", tabindex: -1 },
    terminals.length ? [head("Terminals"), ...terminals.map(row)] : "",
    head("New Terminal"), ...rows.filter((r) => r.zone).map((r, i) => row(r, terminals.length + i)));
  el.addEventListener("mouseleave", () => { fanPreviewEnd(); el.classList.remove("fading"); });
  document.body.append(el);
  // Above the Target, and inside the window.
  const r = anchor.getBoundingClientRect();
  el.style.left = `${Math.max(8, Math.min(r.left, innerWidth - el.offsetWidth - 8))}px`;
  el.style.bottom = `${innerHeight - r.top + 6}px`;
  anchor.classList.add("on");
  select = { el, bar, rows, at: -1 };
  // The select takes the keys, however it was opened: a click doesn't move the focus in WebKit, so
  // it could have stayed in a Plugin's page, which would take Esc and the arrows for itself.
  el.focus();
  if (keyboard) mark(Math.max(0, rows.findIndex((x) => x.on)));
}

// ---------- references to what you select ----------
let pending = null;
/** After a selection in a Viewer, offers to reference it: lines of the source as `@path#L3-5`,
 *  anything else as the path and the quoted text. The bar shows the short name, with its Badge. */
export function offerReference(e, viewer) {
  const ask = document.getElementById("ask");
  const selection = getSelection();
  const text = selection.toString().trim();
  if (!text || !viewer.body.contains(selection.anchorNode)) return;
  const { file } = viewer, short = base(file.path) + badgeText(file.root);
  const source = selection.anchorNode.parentElement?.closest("pre.hl");
  if (source) {
    const lineOf = (node, offset) => { const r = document.createRange(); r.setStart(source, 0); r.setEnd(node, offset); return r.toString().split("\n").length; };
    const [a, b] = [lineOf(selection.anchorNode, selection.anchorOffset), lineOf(selection.focusNode, selection.focusOffset)].sort((x, y) => x - y);
    const lines = `${a}${b > a ? `-${b}` : ""}`;
    pending = { chip: `@${base(file.path)}#L${lines}${badgeText(file.root)}`, say: (path) => `@${path}#L${lines}`, ref: (path) => ({ path, lines }) };
  } else {
    const quote = text.replace(/\s+/g, " ");
    pending = { chip: `@${short} “${quote.length > 26 ? quote.slice(0, 26) + "…" : quote}”`, say: (path) => `@${path} ("${quote}")`, ref: (path) => ({ path, quote }) };
  }
  Object.assign(pending, { file, viewer });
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
    const { viewer, ...reference } = pending;
    pending = null;
    // A Reference added from the Loose Viewer keeps it (ADR 0018).
    viewer.keep();
    addReference(reference);
    if (focus) focusBar(viewer);
  };
  document.getElementById("askBtn").onclick = () => add(true);
  document.getElementById("refBtn").onclick = () => add(false);
  addEventListener("mousedown", (e) => { if (!e.target.closest?.("#ask")) ask.style.display = "none"; });
}
