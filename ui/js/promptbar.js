// The prompt bar at the foot of a Viewer or of a Plugin's Card that has one, the History's among
// them (ADR 0016): it shows its Target (the Terminal Prompts
// go to), sends a Prompt there with the references waiting, or offers other ways to send it (the
// fan, ⌘⏎). While an Agent waits on its Card (`yap … --wait`), it's a reply bar instead: who waits
// and why, a text field, and Done.

import { h, base, toast } from "./dom.js";
import { sendPrompt, replyWait, closeWait, referencePaths } from "./backend.js";
import { stateDot, stateTitle } from "./terminal.js";
import { refresh } from "./layout.js";
import { W, badgeText } from "./workspace.js";
import { chord, keys } from "./keys.js";

/** What main.js provides: the Target (`target()`), every Terminal (`terminals()`), the Terminal
 *  with a Session id (`terminalById(id)`), `pick(terminal)` to make one the Target,
 *  `show(terminal)` to bring it into view, and `newTerminal(card, zone, prompt)`, which opens a
 *  Terminal on side `zone` of `card` starting the Agent with `prompt`. */
export const barHooks = { target: () => null, terminals: () => [], terminalById: () => null, pick: () => {}, show: () => {}, newTerminal: () => {} };

/** References waiting to go with the next Prompt or Reply: `{ chip, file, say, ref, at }`. `file` is
 *  the `{ root, path }` it's about, if any. Given its path as the Agent can open it, `say(path)` is
 *  what a Prompt says, and `ref(path)` what a Reply carries (`{ path, lines }`, `{ path, quote }`,
 *  `{ commit }`). `at` is when it was added: a Reply carries those added while its Agent waits. */
const references = [];
/** Every prompt bar, with its Card. */
const bars = new Set();

/** The prompt bar of `card` (a Viewer, or a Plugin's Card). */
export function promptBar(card) {
  card.waits ??= [];
  const bar = { card };
  bar.refs = h("span", { class: "refs" });
  bar.input = h("input");
  bar.input.addEventListener("keydown", (e) => {
    if (e.key !== "Enter") return;
    e.preventDefault();
    if (card.waits.length) reply(bar, false);
    else if (chord(e).cmd) openFan(bar);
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

/** Sends what's in `bar` to the Target, through the core, which decides where it goes (#3, #4), or to
 *  a new Terminal on the right when there's none.
 *  When nothing was sent, the Prompt and its references stay. */
async function send(bar) {
  if (!hasPrompt(bar)) return;
  const target = barHooks.target();
  if (!target) { sendToNew(bar, "right"); return; }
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
  if (["sent", "started", "queued"].includes(sent.kind)) clear(bar);
}

/** Opens a new Terminal on side `zone` of the bar's Card, starting the Agent with the Prompt. */
async function sendToNew(bar, zone) {
  if (!hasPrompt(bar)) return;
  barHooks.newTerminal(bar.card, zone, await promptText(bar, { fresh: true }));
  toast(`Starting ${W.agent} in a new Terminal`);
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

/** Puts the cursor in `card`'s bar. */
export function focusBar(card) {
  [...bars].find((b) => b.card === card)?.input.focus();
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
    bar.input.placeholder = referencesOf(wait).length ? "Your Reply, with the references  ⏎" : "Reply (reference lines or a commit to add them)  ⏎";
    bar.tail.replaceChildren(
      card.waits.length > 1 ? h("span", { class: "more" }, `${card.waits.length - 1} more waiting`) : "",
      h("button", { class: "chip mini done", title: "Done: reply with nothing to add", onclick: () => reply(bar, true) }, "Done"));
    return;
  }
  const target = barHooks.target();
  bar.lead.replaceChildren(h("button", { class: "target", title: "The Terminal Prompts go to: click to pick another", onclick: (e) => openTargets(e.currentTarget) },
    target ? [stateDot(target.overview.state, stateTitle(target)), target.label(), W.name ? h("span", { class: "d" }, ` · ${W.name}`) : ""] : "New Terminal"));
  bar.input.placeholder = placeholder(target, card, references.length > 0);
  bar.tail.replaceChildren(
    h("button", { class: "fanbtn", title: `Other ways to send (${keys("⌘⏎")})`, onclick: () => openFan(bar) }, "▾"),
    h("span", { class: "kbd" }, "⏎"));
}

/** What ⏎ does with the Target, in a few words. */
function action(target) {
  const running = target?.running;
  if (!target) return { hint: `Start ${W.agent} in a new Terminal` };
  if (!running) return { send: "Send", hint: "Message the Terminal" };
  if (running.kind === "agent") return { send: "Send", hint: `Message ${running.name}` };
  if (running.kind === "prompt") return { send: `Start ${W.agent}`, hint: `Start ${W.agent}` };
  if (running.kind === "program") return { send: "Queue", hint: `Queue for ${W.agent} once ${running.name} ends` };
  return { send: "Send", hint: `${running.name} has no shell integration: start ${W.agent} yourself` };
}

function placeholder(target, card, withRefs) {
  const { hint } = action(target);
  if (withRefs) return `What about it?  ⏎ ${hint.charAt(0).toLowerCase()}${hint.slice(1)}`;
  return card.kind === "viewer" ? `${hint}…  (select text to reference it)` : `${hint}…`;
}

// ---------- the menus: the Target's, and the fan ----------
let menu = null;
function closeMenu() { menu?.remove(); menu = null; }
addEventListener("mousedown", (e) => { if (menu && !e.target.closest?.(".barmenu")) closeMenu(); }, true);
addEventListener("keydown", (e) => { if (menu && e.key === "Escape") { e.stopPropagation(); closeMenu(); } }, true);

/** A menu of `items` (`{ label, onpick, on }`) above `anchor`. */
function openMenu(anchor, items) {
  closeMenu();
  const r = anchor.getBoundingClientRect();
  menu = h("div", { class: "barmenu", style: `left:${r.left}px; bottom:${innerHeight - r.top + 6}px` },
    items.map((it) => h("button", { class: "mi" + (it.on ? " on" : ""), onclick: () => { closeMenu(); it.onpick(); } }, it.label)));
  document.body.append(menu);
}

/** Lists the Terminals: picking one makes it the Target. */
function openTargets(anchor) {
  const target = barHooks.target();
  const terminals = barHooks.terminals();
  if (!terminals.length) { toast("No Terminal is open: a Prompt opens one"); return; }
  openMenu(anchor, terminals.map((t) => ({
    label: [stateDot(t.overview.state, stateTitle(t)), t.label(), h("span", { class: "d" }, ` Terminal ${t.id}`)],
    on: t === target,
    onpick: () => { barHooks.pick(t); paintBars(); },
  })));
}

/** The fan: what ⏎ would do with the Target, then the Prompt in a new Terminal right or below. */
function openFan(bar) {
  if (!hasPrompt(bar)) { toast("Type a prompt first"); return; }
  const target = barHooks.target();
  openMenu(bar.tail, [
    ...(target ? [{ label: action(target).send, onpick: () => send(bar) }] : []),
    { label: "New Terminal right", onpick: () => sendToNew(bar, "right") },
    { label: "New Terminal below", onpick: () => sendToNew(bar, "bottom") },
  ]);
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
    addReference(reference);
    if (focus) focusBar(viewer);
  };
  document.getElementById("askBtn").onclick = () => add(true);
  document.getElementById("refBtn").onclick = () => add(false);
  addEventListener("mousedown", (e) => { if (!e.target.closest?.("#ask")) ask.style.display = "none"; });
}
