# Plugins draw Cards in a sandbox, behind one interface

_ADR 0013 adds a Backend beside a Plugin's Card, a program that does what this sandbox can't, ADR 0014 ships Built-in Plugins inside yap, and ADR 0016 grows the interface below (a prompt bar, References, opening files, syntax colours) as the History becomes one. What follows holds for a Plugin's Frontend._

A Plugin (issue #14) draws one kind of Card. It's web code that yap loads into a sandboxed iframe in that Card. yap calls it and it responds, through one interface that is the same for every Plugin. It can't start programs, read files, use the network or call yap's commands: what it needs, yap does for it through the interface. In the end yap's own Cards become Plugins too. wat is the first, to find out what the interface needs.

| Who calls | Call | What for |
|---|---|---|
| yap | `open(input)` | draw this |
| yap | `receive(message)` | the command that opened the Card sent a message |
| yap | `find()`, optional | you pressed ⌘F: the Plugin shows its own find |
| Plugin | `setTitle(text)` | name the tab |
| Plugin | `send(message)` | send the command that opened the Card a message |
| Plugin | `respond(response)` | respond to that command; yap closes the Card |

yap also sets the Theme's colours as `--yap-*` CSS variables, and its `color-scheme`, on the Plugin page's root, and updates them when the Theme changes (#22). A Plugin uses them like any CSS variable. A colour's name in kebab case, after `--yap-`, is the variable: `cardBorder` is `--yap-card-border`, `terminal.red` is `--yap-terminal-red`. `docs/themes.md` lists them all.

Inputs, messages and responses are JSON that yap passes on without looking inside, so yap knows nothing about any one Plugin. A Plugin is a folder with `plugin.json` (its name, and the version of the interface it's written for), `index.html` and `plugin.js`. `yap plugin open <name> [<file>] --wait` opens its Card and prints its response, as `--wait` does for a Reply.

A Plugin calls the interface through a `yap` object that yap's script puts in its page: `yap.register({ open, receive, find })` says what yap may call, and `yap.setTitle`, `yap.send` and `yap.respond` are the Plugin's calls. `docs/plugins.md` says how to write one.

## The sandbox

yap builds each Plugin's page itself, from its `index.html` and `plugin.js`, and loads it with `srcdoc` into `<iframe sandbox="allow-scripts">`. So the Plugin has no origin of its own to speak of: it can't reach yap's page or commands, and can't navigate its window. The trial on macOS (#14) found what keeps it from the network, and each rule is needed:

- a policy at the top of its page: `default-src 'none'`, plus inline styles and `data:` images and fonts;
- scripts allowed by their **hash**, not a nonce, since with a nonce `import()` still reached the network, so a script written into `index.html` doesn't run;
- the policy and yap's script are the first thing in the page, before any of the Plugin's markup, so nothing the markup holds (a comment holding `<head>`, a script before the head) runs before the policy;
- yap's script removes `RTCPeerConnection` before the Plugin's runs, and from the window of any frame as the Plugin asks for it, and removes frames and `<object>`s from the page;
- `frame-src 'none'` on **yap's own page**, so a Plugin can't send data out by navigating its own frame (`srcdoc` frames still load).

**Residual risk: WebRTC.** A policy doesn't cover frames of `about:blank` or `srcdoc`, and each has a fresh window with its own `RTCPeerConnection`, through which a hostile Plugin could reach the network (STUN, data channels). yap's script closes the ways to a child window it can hook (`contentWindow`, `contentDocument`) and removes frames at the next microtask, but a Plugin that inserts a frame and reads `window[0]` in the same task still gets a fresh one. So a Plugin's isolation from the network is only as good as your trust in the Plugin you install.

Of these, only the policy and `frame-src` are enforced by the engine. On Linux (WebKitGTK) a Plugin is kept from yap's commands only by Tauri's secret invoke key, which the page never gives it. Nothing here weakens that.

## Commands

`yap plugin open <name> [<file>] --wait` is one request to yap's endpoint (ADR 0005) that stays open. yap writes a JSON object per line on it: `opened` with the Card's id, each `message` the Plugin sends, then the ending, `response` or `closed`, and a blank line every 500 ms, so a failed write finds a command that has gone and closes its Card. If yap quits the stream just ends, so the command exits 1, unlike closing the Card, which prints `Closed: …`. The command sends the Plugin a message with a request of its own, naming the Card. Installing is not a request: `yap plugin install` copies the Plugin into the `plugins` folder of yap's own folder, and needs no running yap.

## Considered Options

- **A process per Plugin, speaking JSON-RPC over stdio, with a web page it serves** (`DESIGN.md`, section 6): any language works, but a process can run anything, so a permission list wouldn't hold it. It's also a lot to run for something that draws a Card and responds.
- **A program yap runs for each call**: any language works too, but it can't draw a Card, so yap's own Cards could never become Plugins.
- **A webview per Plugin instead of an iframe**: needs Tauri's `unstable` feature, and native views don't fold with the CSS of ADR 0002.
- **wat's Card connecting to the wat app for shared Drafts**: no `send` and `receive`, but Plugins would need the network.
- **Agents running a yap command to ask a Round**: no change to wat's CLI, but Agents would need other instructions inside yap, and the wat app would never hear of the Round.

## Consequences

- Moving an iframe in the page reloads it, and every Layout change moves every Card. So Plugins' iframes need a layer of their own, outside the Layout, kept over their Cards by CSS anchors (or, in an engine without them, by a script).
- Key presses stay inside an iframe. yap adds a script to each Plugin's page that passes ⌘ shortcuts on to yap, and nothing else.
- A Plugin has no storage. What must last is kept by the program that opened its Card.
- A Plugin's Card isn't saved with the Layout, so it doesn't come back when yap starts again. (A Plugin with a Backend's does: ADR 0013.)
