// A Terminal: a Card with xterm.js running one Session, named after what runs in its foreground,
// with the file paths in its output as links to the files of its Project.

import { h, base } from "./dom.js";
import { locatePaths, sessionProject } from "./backend.js";
import { startDrag } from "./layout.js";
import { TERMINAL, iconOf } from "./icons.js";

const { invoke, Channel } = window.__TAURI__.core;

// Aura Dark's terminal colours, from the theme's own `terminal.*` entries, as Cursor shows them.
const AURA_DARK = {
  background: "#15141b", foreground: "#cdccce", cursor: "#adacae", cursorAccent: "#2d2d2d", selectionBackground: "#3d375e7f",
  black: "#15141b", red: "#ff6767", green: "#61ffca", yellow: "#ffca85", blue: "#a277ff", magenta: "#61ffca", cyan: "#a277ff", white: "#cdccce",
  brightBlack: "#2d2d2d", brightRed: "#ffca85", brightGreen: "#a277ff", brightYellow: "#ffca85", brightBlue: "#a277ff", brightMagenta: "#61ffca", brightCyan: "#61ffca", brightWhite: "#edecee",
};

/** The fewest columns and rows the terminal keeps before its Split folds: enough for Claude
 *  Code's prompt and a few lines of its output. */
const MIN_COLS = 60, MIN_ROWS = 12;

// A path as programs print it: with an extension (`DESIGN.md`, `src/main.rs:12`), or with at least
// one folder (`docs/adr/0001`). The core decides which ones are files.
const PATH = String.raw`(?:~\/|\/|\.{1,2}\/)?(?:[\w@+-][\w.@+-]*\/)*[\w@+-][\w.@+-]*\.[A-Za-z][A-Za-z0-9]{0,7}(?::\d+(?::\d+)?)?|(?:~\/|\/|\.{1,2}\/)?(?:[\w@+-][\w.@+-]*\/)+[\w@+-][\w.@+-]*`;
/** How long the page trusts what the core said about a printed path: files come and go while
 *  Claude Code works. */
const LINK_TTL = 5000;
/** How often a Terminal asks what runs in its foreground, to rename itself. */
const NAME_POLL_MS = 1000;

/**
 * Creates a Terminal. `hooks` get the links: `hover(link, event)`, `leave()`, `click(link, event)`
 * and `dragStart()`, where a link is `{ root, path }`; `ended(card)` once its Program exits,
 * `canClose(card)`, and `renamed(card)` when its name or title changes. `headExtras(card)` gives
 * the buttons for the Card's top bar. With `near` (a Session id), its shell starts in that
 * Session's Working directory.
 */
export function createTerminal(hooks, headExtras, { near = null } = {}) {
  const title = h("span", { class: "title", title: "What runs in this Terminal" }, "shell");
  const screen = h("div", { class: "terminal" });
  const close = h("button", { class: "chip", title: "Close: ends what runs in it", onclick: () => invoke("close_session", { id: card.id }) }, "✕");
  const head = h("div", { class: "toolbar head" }, h("span", { class: "grip" }, "⠿"), iconOf(TERMINAL), title, h("div", { class: "spacer" }));
  const el = h("div", { class: "card termcard" }, head, h("div", { class: "frame" }, screen));

  const term = new Terminal({
    theme: AURA_DARK,
    fontFamily: "Menlo, monospace",
    fontSize: 13,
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

  let send = () => {}, poll = 0, programTitle = "";
  const card = {
    kind: "terminal",
    el,
    /** The Session's id, once it started. */
    id: null,
    closable: () => hooks.canClose(card),
    label: () => title.textContent,
    title: () => programTitle || `A Terminal running ${title.textContent}`,
    /** What the window's title shows while this is the Terminal used last. */
    windowTitle: () => programTitle || title.textContent,
    iconEl: () => iconOf(TERMINAL),
    root: () => sessionProject(card.id).then((p) => p.root),
    dispose() {
      clearInterval(poll);
      if (card.id !== null) invoke("close_session", { id: card.id }).catch(() => {});
      term.dispose();
    },
    /** Types `text` into Claude Code's prompt as one paste and sends it with Enter. */
    sendPrompt(text) {
      // As a bracketed paste when the Program asked for it, so its newlines don't send early.
      send(term.modes.bracketedPasteMode ? `\x1b[200~${text}\x1b[201~` : text);
      send("\r");
    },
    focus: () => term.focus(),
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
    /** Opens the terminal in its Card (which must be on screen) and starts the Session. */
    async start(onError) {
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
      linkPaths(term, screen, hooks, () => card.id);

      const output = new Channel();
      output.onmessage = (bytes) => term.write(new Uint8Array(bytes));
      const ended = new Channel();
      ended.onmessage = () => { clearInterval(poll); hooks.ended(card); };
      let id;
      try {
        id = await invoke("open_session", { rows: term.rows, cols: term.cols, near, output, ended });
      } catch (e) {
        onError(e);
        return;
      }
      card.id = id;
      const rename = () => invoke("session_name", { id }).then((name) => {
        if (!name || name === title.textContent) return;
        title.textContent = name;
        hooks.renamed(card);
      }, () => {});
      rename();
      poll = setInterval(rename, NAME_POLL_MS);
      send = (data, binary = false) => invoke("write_session", { id, data, binary }).catch((e) => console.error("yap:", e));
      term.onData((data) => send(data));
      term.onBinary((data) => send(data, true));

      // Shift+Enter starts a new line in Claude Code's prompt instead of sending it. xterm.js 6 can't
      // report Shift+Enter apart from Enter, so send what Option+Enter would: ESC then CR.
      // Cmd+Backspace deletes the line, as in iTerm2 and Ghostty: it sends Ctrl+U, which zsh and
      // Claude Code's prompt take as "kill the line".
      const SHORTCUTS = [
        { key: "Enter", shift: true, meta: false, bytes: "\x1b\r" },
        { key: "Backspace", shift: false, meta: true, bytes: "\x15" },
      ];
      term.attachCustomKeyEventHandler((event) => {
        const shortcut = SHORTCUTS.find((s) => s.key === event.key && s.shift === event.shiftKey
          && s.meta === event.metaKey && !event.ctrlKey && !event.altKey);
        if (!shortcut) return true;
        if (event.type === "keydown") send(shortcut.bytes);
        return false;
      });

      term.onResize(({ rows, cols }) => invoke("resize_session", { id, rows, cols }).catch((e) => console.error("yap:", e)));
      // A Card hidden in a Stack keeps its size, so the Program isn't told to redraw for nothing.
      new ResizeObserver(() => fit.fit()).observe(screen);

      term.onTitleChange((t) => {
        programTitle = t;
        hooks.renamed(card);
      });
      term.focus();
    },
  };
  /** Shows ✕ only while the Terminal can be closed: the last one can't, yap quits when its Program
   *  exits. */
  card.paintClose = () => (close.hidden = !card.closable());
  head.append(...headExtras(card), close);
  return card;
}

/** Makes the file paths in `term`'s output links. Clicks are taken on mousedown, before xterm.js
 *  starts a selection, so a path can also be dragged out as a new Viewer. */
function linkPaths(term, screen, hooks, sessionId) {
  const known = new Map();
  let hovered = null;

  async function locate(printed) {
    const now = Date.now();
    const missing = [...new Set(printed)].filter((p) => !(known.get(p)?.at > now - LINK_TTL));
    if (missing.length) {
      try {
        const { root, found } = await locatePaths(sessionId(), missing);
        missing.forEach((p, i) => known.set(p, { at: now, file: found[i] ? { root, path: found[i] } : null }));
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
      // The line's text, and for each UTF-16 unit the column it's drawn in: wide characters (emoji,
      // Claude Code's ⏺) take two.
      let text = "";
      const column = [];
      for (let x = 0; x < line.length; x++) {
        const cell = line.getCell(x);
        if (!cell || cell.getWidth() === 0) continue;
        const chars = cell.getChars() || " ";
        for (let k = 0; k < chars.length; k++) { text += chars[k]; column.push(x); }
      }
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
            hover: (event) => { hovered = file; hooks.hover(file, event); },
            leave: () => { hovered = null; hooks.leave(); },
          });
        });
        callback(links.length ? links : undefined);
      });
    },
  });

  screen.addEventListener("mousedown", async (e) => {
    if (!hovered || e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const file = hovered;
    const dragged = await startDrag(e, { file }, base(file.path), hooks.dragStart);
    if (!dragged) hooks.click(file, e);
  }, true);
}
