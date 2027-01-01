// A Terminal: a Card with xterm.js running one Session, named after what runs in its foreground,
// with its Agent's state as a dot, the Prompts queued for it as a badge, and the file paths in its
// output as links to the files of the Workspace.

import { h, base, toast } from "./dom.js";
import { MAC, chord, linkClick } from "./keys.js";
import { locatePaths, sessionRunning, cancelQueue, copyFromSession, openLink } from "./backend.js";
import { startDrag } from "./layout.js";
import { W, fontStack } from "./workspace.js";
import { TERMINAL, iconOf } from "./icons.js";
import { terminalTheme, findingTheme } from "./theme.js";

const { invoke, Channel } = window.__TAURI__.core;

/** The fewest columns and rows the terminal keeps before its Split folds: enough for Claude
 *  Code's prompt and a few lines of its output. */
const MIN_COLS = 60, MIN_ROWS = 12;

// A path as programs print it: with an extension (`DESIGN.md`, `src/main.rs:12`), or with at least
// one folder (`docs/adr/0001`). The core decides which ones are files.
const PATH = String.raw`(?:~\/|\/|\.{1,2}\/)?(?:[\w@+-][\w.@+-]*\/)*[\w@+-][\w.@+-]*\.[A-Za-z][A-Za-z0-9]{0,7}(?::\d+(?::\d+)?)?|(?:~\/|\/|\.{1,2}\/)?(?:[\w@+-][\w.@+-]*\/)+[\w@+-][\w.@+-]*`;
// A link to the web as programs print it, up to a space, a quote, a bracket or the line of a box.
const URL_TEXT = /https?:\/\/[^\s"'`<>\u2500-\u257f]+/gi;
/** How many rows a wrapped line is followed up and down for a link: enough for any real one. */
const LINK_ROWS = 20;
/** How long the page trusts what the core said about a printed path: files come and go while
 *  Claude Code works. */
const LINK_TTL = 5000;
/** How often a Terminal asks what runs in it, to rename itself. */
const NAME_POLL_MS = 1000;

/** The dot for an Agent state (`working`, `blocked`, `done`, `error`, `idle`), or "" without one. */
export const stateDot = (state, title = state) => (state ? h("span", { class: `dot s-${state}`, title }) : "");

/** `link` without what ends the sentence it's in: punctuation, and a bracket it doesn't open. */
function trimLink(link) {
  for (;;) {
    const last = link.at(-1), opens = { ")": "(", "]": "[", "}": "{" }[last];
    if (!/[.,;:!?*]/.test(last) && !(opens && link.split(last).length > link.split(opens).length)) return link;
    link = link.slice(0, -1);
  }
}

/**
 * Creates a Terminal. `hooks` get the links: `hover(link, event)`, `leave()`, `click(link, event)`
 * and `dragStart()`, where a link is `{ root, path }`; `ended(card)` once its Program exits,
 * `close(card)` when you close it, `renamed(card)` when its name or title changes, `used(card)` when you use it, and `overview(card, before)` when
 * its Agent state or queue changes. `headExtras(card)` gives the buttons for the Card's top bar.
 * Its shell starts in `dir`, or the Workspace root, resuming `conversation`, running `run` or
 * starting the default Agent with `prompt` when given. `hears` comes with a `run` a Plugin's Backend
 * asked to hear the end of, and goes back to the core with it.
 */
export function createTerminal(hooks, headExtras, { dir = null, conversation = null, run = null, hears = null, prompt = null } = {}) {
  const title = h("span", { class: "title", title: "What runs in this Terminal" }, "shell");
  const dot = h("span", { class: "dotslot" });
  // Its number, as its `YAP_TERMINAL` and the reply bar give it, shown once its Session started;
  // a narrow Card drops the word "terminal".
  const number = h("span", { class: "termid", hidden: true });
  const cancel = (e) => { e.stopPropagation(); cancelQueue(card.id).catch((err) => console.error("yap:", err)); };
  const queuedTitle = "Prompts waiting for this Terminal: click to cancel them";
  const queued = h("button", { class: "queued", hidden: true, title: queuedTitle, onclick: cancel });
  const screen = h("div", { class: "terminal" });
  const close = h("button", { class: "chip", title: "Close: ends what runs in it", onclick: () => hooks.close(card) }, "✕");
  const head = h("div", { class: "toolbar head" }, h("span", { class: "grip" }, "⠿"), iconOf(TERMINAL), dot, title, number, queued, h("div", { class: "spacer" }));
  const el = h("div", { class: "card termcard" }, head, h("div", { class: "frame" }, screen));

  const term = new Terminal({
    theme: terminalTheme(),
    fontFamily: fontStack(),
    fontSize: W.font.size,
    cursorBlink: true,
    scrollback: 10000,
    // Option stays Option: on Swiss and German layouts it types @, [, ], {, }, | and ~.
    macOptionIsMeta: false,
    // The Unicode 11 widths need it, so emoji take the two columns Claude Code expects.
    allowProposedApi: true,
  });
  const fit = new FitAddon.FitAddon();
  term.loadAddon(fit);
  term.loadAddon(new Unicode11Addon.Unicode11Addon());
  term.unicode.activeVersion = "11";

  // One more than the find bar counts, so it knows there are more.
  const search = new SearchAddon.SearchAddon({ highlightLimit: 1001 });
  term.loadAddon(search);

  let send = () => {}, poll = 0, programTitle = "", disposed = false;
  const card = {
    kind: "terminal",
    el,
    /** The Session's id, once it started: its `YAP_TERMINAL`. */
    id: null,
    /** What runs in it, as the core last said: `{ kind, name }`, or null. */
    running: null,
    /** Its Agent state and queue: `{ state, kind, message, queued }`, state being null without an
     *  Agent. */
    overview: { state: null, kind: null, message: null, queued: 0 },
    closable: () => true,
    /** What's saved of it: the app knows where its Session is by then. */
    saved: () => ({ kind: "terminal", session: card.id, dir, conversation }),
    label: () => title.textContent,
    title: () => programTitle || `A Terminal running ${title.textContent}`,
    /** The title its Program set, or "". */
    ownTitle: () => programTitle,
    iconEl: () => iconOf(TERMINAL),
    /** What its tab shows after the name: the Agent's dot, and the Prompts queued. */
    badges: () => [stateDot(card.overview.state, stateTitle(card)), card.overview.queued ? h("button", { class: "badge queued", title: queuedTitle, onclick: cancel }, `${card.overview.queued} queued`) : ""],
    dispose() {
      disposed = true;
      clearInterval(poll);
      if (card.id !== null) invoke("close_session", { id: card.id }).catch(() => {});
      term.dispose();
    },
    focus: () => term.focus(),
    /** What find looks through (find.js). */
    finding: { term, search },
    /** Draws it in the font the Settings choose. */
    applyFont() {
      if (term.options.fontFamily === fontStack() && term.options.fontSize === W.font.size) return;
      term.options.fontFamily = fontStack();
      term.options.fontSize = W.font.size;
      if (card.id !== null) fit.fit();
    },
    /** Draws it in the Theme's colours. */
    applyTheme() {
      term.options.theme = card.finding.finder ? findingTheme() : terminalTheme();
    },
    /** The fewest pixels the Card needs for `MIN_COLS` × `MIN_ROWS`, once it's on screen. */
    minimum() {
      const r = screen.querySelector(".xterm-screen")?.getBoundingClientRect();
      if (!r?.width || !term.cols) return null;
      const frame = getComputedStyle(el.querySelector(".frame"));
      const padX = parseFloat(frame.paddingLeft) + parseFloat(frame.paddingRight), padY = parseFloat(frame.paddingTop) + parseFloat(frame.paddingBottom);
      return {
        w: Math.ceil((MIN_COLS + 1) * (r.width / term.cols) + padX + 2),
        h: Math.ceil(MIN_ROWS * (r.height / term.rows) + padY + head.offsetHeight + 2),
      };
    },
    /** Opens the terminal in its Card (which must be on screen), focuses it if `focus`, and starts
     *  the Session. */
    async start(onError, focus) {
      term.open(screen);
      try {
        const webgl = new WebglAddon.WebglAddon();
        // The GPU can take the context back (sleep, driver reset): fall back to the DOM renderer.
        webgl.onContextLoss(() => webgl.dispose());
        term.loadAddon(webgl);
      } catch (e) {
        console.warn("yap: no WebGL, drawing with the DOM renderer", e);
      }
      fit.fit();
      if (focus) term.focus();
      linkPaths(term, screen, hooks, card);
      // A Program copies through its Terminal (OSC 52).
      term.parser.registerOscHandler(52, (sequence) => {
        copyFromSession(sequence).catch((e) => toast(String(e)));
        return true;
      });

      const output = new Channel();
      output.onmessage = (bytes) => term.write(new Uint8Array(bytes));
      const ended = new Channel();
      ended.onmessage = () => { clearInterval(poll); hooks.ended(card); };
      const overview = new Channel();
      overview.onmessage = (o) => {
        const before = card.overview;
        card.overview = o;
        paintOverview();
        hooks.overview(card, before);
      };
      let id;
      try {
        id = await invoke("open_session", { rows: term.rows, cols: term.cols, dir, conversation, run, hears, prompt, output, overview, ended });
      } catch (e) {
        if (!disposed) onError(e);
        return;
      }
      // Closed before its Session was there.
      if (disposed) { invoke("close_session", { id }).catch(() => {}); return; }
      card.id = id;
      number.replaceChildren(h("span", { class: "long" }, "terminal "), `#${id}`);
      number.title = `Terminal ${id}: its YAP_TERMINAL`;
      number.hidden = false;
      const rename = () => sessionRunning(id).then((running) => {
        card.running = running;
        if (!running || running.name === title.textContent) return;
        title.textContent = running.name;
        hooks.renamed(card);
      }, () => {});
      rename();
      poll = setInterval(rename, NAME_POLL_MS);
      send = (data, binary = false) => invoke("write_session", { id, data, binary }).catch((e) => console.error("yap:", e));
      term.onData((data) => send(data));
      term.onBinary((data) => send(data, true));

      // Shift+Enter starts a new line in Claude Code's prompt instead of sending it. xterm.js 6 can't
      // report Shift+Enter apart from Enter, so send what Option+Enter would: ESC then CR.
      // Cmd+Backspace (Ctrl+Shift+Backspace on Linux) deletes the line, as in iTerm2 and Ghostty: it
      // sends Ctrl+U, which zsh and Claude Code's prompt take as "kill the line".
      term.attachCustomKeyEventHandler((event) => {
        const { cmd, shift, key } = chord(event);
        let bytes = null;
        if (event.key === "Enter" && event.shiftKey && !event.metaKey && !event.ctrlKey && !event.altKey) bytes = "\x1b\r";
        else if (cmd && !shift && key === "Backspace") bytes = "\x15";
        else if (!MAC && cmd && !shift && key === "c") {
          // Ctrl+Shift+C copies the selection; plain Ctrl+C stays the Program's interrupt.
          if (event.type === "keydown") navigator.clipboard.writeText(term.getSelection()).catch((e) => console.error("yap:", e));
          return false;
        }
        // Ctrl+Shift+V pastes through the page's own paste, which xterm.js takes: nothing for it to send.
        else if (!MAC && cmd && !shift && key === "v") return false;
        if (bytes === null) return true;
        if (event.type === "keydown") send(bytes);
        return false;
      });

      term.onResize(({ rows, cols }) => invoke("resize_session", { id, rows, cols }).catch((e) => console.error("yap:", e)));
      // A Card hidden in a Stack keeps its size, so the Program isn't told to redraw for nothing.
      new ResizeObserver(() => fit.fit()).observe(screen);

      term.onTitleChange((t) => {
        programTitle = t;
        hooks.renamed(card);
      });
      hooks.renamed(card);
    },
  };
  function paintOverview() {
    dot.replaceChildren(stateDot(card.overview.state, stateTitle(card)));
    queued.hidden = !card.overview.queued;
    queued.textContent = `${card.overview.queued} queued`;
  }

  head.append(...headExtras(card), close);
  // Using a Terminal makes it the Target again, over one picked in a prompt bar.
  el.addEventListener("focusin", () => hooks.used(card));
  el.addEventListener("mousedown", () => hooks.used(card));
  return card;
}

/** What a Terminal's dot says on hover: its Agent state, and its message. */
export function stateTitle(card) {
  const { state, kind, message } = card.overview;
  if (!state) return "";
  return `${card.label()} is ${state}${kind ? ` (${kind})` : ""}${message ? `: ${message}` : ""}`;
}

/** The text of a row of the buffer, and for each UTF-16 unit the column it's drawn in: wide characters
 *  (emoji, Claude Code's ⏺) take two. */
function rowText(line) {
  let text = "";
  const column = [];
  for (let x = 0; x < line.length; x++) {
    const cell = line.getCell(x);
    if (!cell || cell.getWidth() === 0) continue;
    const chars = cell.getChars() || " ";
    for (let k = 0; k < chars.length; k++) { text += chars[k]; column.push(x); }
  }
  return { text, column };
}

/** Makes the file paths and the web links in Terminal `card`'s output links: a web link opens in the
 *  browser with `linkClick`, and any other click on it is the Program's. Clicks are taken on mousedown, before
 *  xterm.js starts a selection, so a path can also be dragged out as a new Viewer. The hooks hear
 *  `card` too: it's the Opener of what a click opens (ADR 0018). */
function linkPaths(term, screen, hooks, card) {
  const known = new Map();
  let hovered = null, hoveredLink = null;

  async function locate(printed) {
    const now = Date.now();
    const missing = [...new Set(printed)].filter((p) => !(known.get(p)?.at > now - LINK_TTL));
    if (missing.length) {
      try {
        const found = await locatePaths(card.id, missing);
        missing.forEach((p, i) => known.set(p, { at: now, file: found[i] }));
      } catch {
        return printed.map(() => null);
      }
    }
    return printed.map((p) => known.get(p)?.file);
  }

  term.registerLinkProvider({
    provideLinks(y, callback) {
      const line = term.buffer.active.getLine(y - 1);
      if (!line) return callback(undefined);
      const { text, column } = rowText(line);
      const matches = [...text.matchAll(new RegExp(PATH, "g"))];
      if (!matches.length) return callback(undefined);
      locate(matches.map((m) => m[0].replace(/(?::\d+){1,2}$/, ""))).then((files) => {
        const links = [];
        matches.forEach((m, i) => {
          const file = files[i];
          if (!file) return;
          links.push({
            range: { start: { x: column[m.index] + 1, y }, end: { x: column[m.index + m[0].length - 1] + 1, y } },
            text: m[0],
            decorations: { pointerCursor: true, underline: true },
            activate: () => {},
            // While a button is held, text is being marked: no Peek gets in its way.
            hover: (event) => { hovered = file; if (!event.buttons) hooks.hover(file, event, card); },
            leave: () => { hovered = null; hooks.leave(); },
          });
        });
        callback(links.length ? links : undefined);
      });
    },
  });

  const overLink = (link) => ({ hover: () => { hoveredLink = link; }, leave: () => { hoveredLink = null; } });
  // Links a Program marks as such (OSC 8), whatever their text.
  term.options.linkHandler = {
    activate: () => {},
    hover: (_, link) => overLink(link).hover(),
    leave: () => overLink(null).leave(),
  };
  term.registerLinkProvider({
    provideLinks(y, callback) {
      const buffer = term.buffer.active;
      let first = y - 1, last = y - 1;
      while (first > 0 && y - 1 - first < LINK_ROWS && buffer.getLine(first)?.isWrapped) first--;
      while (last - (y - 1) < LINK_ROWS && buffer.getLine(last + 1)?.isWrapped) last++;
      let text = "";
      const cells = [];
      for (let row = first; row <= last; row++) {
        const drawn = rowText(buffer.getLine(row));
        text += drawn.text;
        for (const x of drawn.column) cells.push({ x: x + 1, y: row + 1 });
      }
      const links = [...text.matchAll(URL_TEXT)].map((m) => {
        const link = trimLink(m[0]);
        return {
          range: { start: cells[m.index], end: cells[m.index + link.length - 1] },
          text: link,
          decorations: { pointerCursor: true, underline: true },
          activate: () => {},
          ...overLink(link),
        };
      }).filter(({ range }) => range.start.y <= y && y <= range.end.y);
      callback(links.length ? links : undefined);
    },
  });

  screen.addEventListener("mousedown", async (e) => {
    if (hoveredLink && e.button === 0 && linkClick(e)) {
      e.preventDefault();
      e.stopPropagation();
      openLink(hoveredLink).catch((err) => toast(String(err)));
      return;
    }
    if (!hovered || e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const file = hovered;
    const dragged = await startDrag(e, { file }, base(file.path), hooks.dragStart);
    if (!dragged) hooks.click(file, e, card);
  }, true);
}
