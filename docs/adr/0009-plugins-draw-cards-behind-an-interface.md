# Plugins draw Cards in a sandbox, behind one interface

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

## Considered Options

- **A process per Plugin, speaking JSON-RPC over stdio, with a web page it serves** (`DESIGN.md`, section 6): any language works, but a process can run anything, so a permission list wouldn't hold it. It's also a lot to run for something that draws a Card and responds.
- **A program yap runs for each call**: any language works too, but it can't draw a Card, so yap's own Cards could never become Plugins.
- **A webview per Plugin instead of an iframe**: needs Tauri's `unstable` feature, and native views don't fold with the CSS of ADR 0002.
- **wat's Card connecting to the wat app for shared Drafts**: no `send` and `receive`, but Plugins would need the network.
- **Agents running a yap command to ask a Round**: no change to wat's CLI, but Agents would need other instructions inside yap, and the wat app would never hear of the Round.

## Consequences

- Moving an iframe in the page reloads it, and every Layout change moves every Card. So Plugins' iframes need a layer of their own, outside the Layout.
- Key presses stay inside an iframe. yap adds a script to each Plugin's page that passes ⌘ shortcuts on to yap, and nothing else.
- A Plugin has no storage. What must last is kept by the program that opened its Card.
