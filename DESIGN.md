# yap: design notes

yap is a terminal app for macOS, built mainly to run Claude Code. It has a plugin system, and [wat](../wat) is its first plugin.

These notes come from an exploratory conversation on 2026-12-03. Nothing here is decided yet. Each section ends with its open questions. Where a fact came from research rather than a test, it says so, and claims marked *unverified* need checking before anything depends on them.

## 1. Is building a terminal hard?

It's easy if you build on a library. A from-scratch terminal is a long project.

A terminal emulator has four parts:

| Part | What it does | Effort from scratch |
|---|---|---|
| PTY | Starts the shell or `claude` in a pseudo-terminal (`openpty`/`forkpty`) and passes bytes both ways | Small |
| Escape-code parser and screen state | Interprets the codes programs send, and keeps the grid, scrollback, the separate screen full-screen apps use, and reflow on resize | Large: this is where the long tail of edge cases lives |
| Renderer | Fonts, colours, the cursor, emoji and wide characters, GPU or CPU drawing | Medium to large |
| Input | Turns key presses, mouse events and pastes into the bytes programs expect | Medium, with many edge cases |

Effort for one developer:

| Route | Effort |
|---|---|
| Terminal from a ready-made library (SwiftTerm or xterm.js) | 2–5 days |
| Terminal on libghostty-vt, where you write the drawing code yourself | 2–5 weeks |
| From scratch, to something you'd use daily | 2–4 months. Emoji width, reflow, input methods and keyboard edge cases are the long tail. |
| No terminal: a native app on the Claude Agent SDK | 2–6 weeks (see section 4) |

## 2. What Claude Code needs from a terminal

Claude Code's docs say it works in any terminal without configuration. Everything below makes it nicer:

- **Truecolor and 256 colours.**
- **Shift+Enter for new lines.** Works without setup in any terminal that supports the kitty keyboard protocol (Claude Code v2.1.269 or later, per the research).
- **Synchronized output (DEC mode 2026).** Claude Code checks for it at startup and uses it to redraw without flicker.
- **Fullscreen mode** (the default for new users since May 2026). Needs the alternate screen and mouse reporting.
- **Bracketed paste.**
- **OSC 52** (clipboard, also over SSH) and **OSC 8** (clickable links).
- **Notifications.** Out of the box, only Ghostty, Kitty and iTerm2 get desktop notifications. yap gets them only if it implements them: through the bell setting, a hook, or **OSC 7501**, which reports each session's status (*unverified*: the spec itself wasn't found).
- **Image paste.** Claude Code reads the clipboard itself on Ctrl+V, so the terminal only has to pass the key through.
- **Correct Unicode width**, so emoji and wide characters line up.

The yap-specific extras worth adding are per-tab session status (OSC 7501) and macOS notifications.

## 3. Building blocks and languages

| Language | Library | Status (late 2026) | Notes |
|---|---|---|---|
| Swift | SwiftTerm | MIT, active | A complete AppKit terminal view with the PTY built in. Its source includes kitty keyboard and synchronized-output support. The most native option, with the least code to write. |
| TypeScript / JS | xterm.js + node-pty | Mature; VS Code's terminal uses it | Runs in Electron or Tauri. Kitty keyboard support is on xterm.js's main branch; *unverified* whether it's in a stable release (latest stable 6.0.0). |
| Swift / C / Zig | libghostty-vt | 1.0 on 2026-11-06, latest 1.0.2. Stable C interface, MIT. | Ghostty's parser, screen state and keyboard/mouse encoding. You write the drawing and the PTY handling. *Unverified*: whether building it needs the Zig toolchain. |
| Rust | alacritty_terminal (0.26) | Solid | Parser and screen state only; you do all the drawing. |
| Rust | wezterm's termwiz | Says its API is still changing a lot | `portable-pty`, also from wezterm, is the useful part for yap. |
| Go | charmbracelet/x/vt | — | Nothing mature for a graphical terminal. |
| Python | pyte | — | Nothing mature for a graphical terminal. |

The first recommendation was Swift + SwiftTerm. yap instead goes with wat's stack (section 5), so it can reuse wat's code and knowledge.

## 4. Alternative considered: no terminal at all

A native app on the Claude Agent SDK (TypeScript or Python), or one that drives `claude -p --output-format stream-json --input-format stream-json`.

- **Keeps:** tools, hooks, skills, sessions, and your own permission dialogs.
- **Loses:** commands that only exist in the terminal (`/theme`, `/terminal-setup`, `/login` and so on). You'd also redraw the whole chat interface yourself.
- **Login:** the docs bar third-party products from using a claude.ai login and point to API keys. *Unverified*: whether a purely personal app may use your own Pro/Max login.

Rejected for now: the goal is to run the real Claude Code TUI.

## 5. Chosen stack: wat's stack

wat is a Tauri 2 app: a Rust backend and one plain HTML page with no build step (wat ADR 0001). yap uses the same setup:

| Part | Choice |
|---|---|
| App shell | Tauri 2 |
| Window contents | **xterm.js** with its WebGL addon (drawing) and Unicode 11 addon (character widths) |
| PTY | **`portable-pty`**, a Rust crate from the wezterm project, used directly. It replaces node-pty, so no Node at runtime. Community plugins such as `tauri-plugin-pty` exist, but their maturity is unchecked, and the direct version is about 100 lines. |
| Rust ↔ web link | A Tauri `Channel` streams the PTY output to xterm.js as **raw bytes**, not one JSON event per chunk. A command sends keystrokes and resizes back. |

How it runs:

1. Rust opens a PTY with `portable-pty` and starts `claude` or the user's shell in it.
2. A reader thread pushes the output through the channel, and xterm.js draws it.
3. xterm.js sends key presses to Rust, which writes them to the PTY.
4. On a window resize, xterm.js works out the new rows and columns, and Rust resizes the PTY.

Things to watch:

- The macOS web view (WKWebView) or the app menu may catch Cmd shortcuts before xterm.js sees them.
- Shift+Enter needs kitty keyboard support in xterm.js, or a small handler that sends what Claude Code expects.
- xterm.js needs either copying into the page (as wat does) or a build step such as Vite.
- *Unverified*: the WebGL addon in WKWebView.

## 6. wat as a plugin

> Replaced by ADR 0009 and issue #14: a Plugin draws a Card in a sandbox, behind one interface. There's no process per plugin, no JSON-RPC and no permissions.

### First idea: wat built into yap (rejected)

wat's logic lives in `wat-core`, which has no Tauri dependency (wat ADR 0001), and the `wat` command posts Rounds to `127.0.0.1` on a port that `WAT_PORT` can change (`crates/wat/src/main.rs`). So yap could use `wat-core` directly, give each tab its own endpoint, and set `WAT_PORT` in each tab's PTY.

A softer version kept wat as its own app: yap shows wat's answering page (as Sharing's remotes do, wat ADR 0005) in a pane, and Rounds carry a session tag.

**Rejected:** both versions are integrations written for wat specifically. They give yap no plugin system, and the goal is a terminal any plugin can extend.

### Chosen direction: a general plugin system, with wat as the first plugin

yap offers plugins:

| A plugin can… | Example: how wat uses it |
|---|---|
| **Add a pane:** beside a tab, floating over it, or as its own tab, holding a web page the plugin serves | wat's answering page next to the Claude tab |
| **Add environment variables to each tab's shell**, with the tab ID filled in | `WAT_SESSION=<tab id>`, so a Round reaches the tab that asked |
| **Subscribe to events:** tab opened or closed, process exited, bell, notification escape codes, and tab output if the user allows it | — |
| **Call back into yap:** open or close its pane, badge a tab, send a notification, type into a tab if allowed | opens the pane when a Round arrives and badges the waiting tab |

How plugins run:

- Each plugin is a **separate process**, in any language.
- A `plugin.toml` manifest names the command and the permissions the plugin asks for.
- yap starts the command, and the two talk **JSON-RPC over stdin/stdout**, as LSP and MCP servers do.
- A plugin can be a small adapter to an app that's already running, so plugins can still be standalone apps:

```
yap ──JSON-RPC (stdio)──▶ `wat plugin` (adapter inside wat's binary)
                              │  talks to the running wat app on 127.0.0.1
pane (web view) ◀── wat's answering page, filtered to this tab's session
```

Why this model:

| Model | Problem |
|---|---|
| Tauri plugins | Compiled into the app, so third parties can't add them. Not a real plugin system. |
| Native Rust libraries loaded at runtime | Rust has no stable binary interface, so they break between compiler versions, and a bad plugin crashes yap. |
| Plugins inside yap's process (as Hyper loads JS) | One slow plugin freezes the terminal. |
| WASM plugins (as Zellij uses) | Safe and fast, but a plugin can't easily be a standalone app. |
| **Separate processes plus web panes (as VS Code does)** | **Chosen.** A crashing plugin can't take yap down, any language works, and wat stays standalone. |

Security:

- Each plugin's pane runs in its own sandboxed web view or iframe.
- Risky permissions, such as reading a tab's output or typing into it, are declared in the manifest and approved once by the user.
- *Unverified*: whether Tauri 2 can give each web view in one window its own restricted permissions. Multiple web views per window were behind its `unstable` flag. Sandboxed iframes are the fallback.

Where a plugin's screen can appear:

- **Beside the terminal:** a side pane. Easy.
- **Floating over the terminal:** yap's window is a web page, so wat's page can pop up over the xterm.js area when a Round arrives and close on Submit. Easy, and it feels as if wat is inside the terminal.
- **Drawn in the terminal's text grid (a TUI):** a separate client and much more work. It couldn't show wat's HTML questions properly. It only pays off for other terminals or SSH.

### Changes needed in wat

- **Session tag:** the `wat` command reads `WAT_SESSION` and adds it to the Round. The menu bar app still shows all Rounds.
- **A local answering endpoint:** Sharing's page and WebSocket without the network listener and QR token. It's localhost only, but still needs a token or an `Origin` check so other web pages can't read Rounds.
- **A `wat plugin` adapter and a manifest.**
- **An ADR in wat** recording the local endpoint and session tags.

Drafts already live in the wat app (wat ADR 0005), so a Round half-answered in yap also shows in the menu bar window. That's probably wanted, but it still needs deciding.

## 7. Name

**yap**: what you do with Claude all day. Lowercase internet slang, alongside wat and akshually. *Unverified*: whether the name is free on GitHub, crates.io, Homebrew or as a macOS app; short names are often taken.

Other names considered: ttyl, hmm, ngl, brb.

## Open questions

1. ~~The plugin protocol: the exact events, calls, permission names and manifest format.~~ Settled: ADR 0009.
2. ~~Per-web-view permissions in Tauri 2, or sandboxed iframes.~~ Settled: sandboxed iframes (ADR 0009).
3. ~~Copying xterm.js into the page, or adding a build step.~~ Settled: copied into `ui/vendor/xterm` (ADR 0001).
4. Shift+Enter and Cmd shortcuts inside WKWebView. For now Shift+Enter sends ESC CR (what Option+Enter sends), because xterm.js 6.0 has no kitty keyboard protocol.
5. ~~The order of work in wat: the session tag and local endpoint first.~~ Settled: wat needs neither (issue #14).
6. ~~Whether the name is free.~~ Settled: yap keeps its name (#15). crates.io has a `yap` parser library, which doesn't matter, and Homebrew has a `yap` transcription tool whose command is also `yap`.
