# Plugins

A Plugin draws one kind of Card. It is web code that yap runs in a sandbox: it can't start programs, read files or use the network, and does only what the interface below allows. A command opens its Card and waits for what the Plugin responds. [ADR 0009](adr/0009-plugins-draw-cards-behind-an-interface.md) says why it looks like this. [wat](https://github.com/SeverinBuchser/wat) is the first Plugin: its Rounds open as Cards in yap.

## Commands

| Command | What it does |
|---|---|
| `yap plugin install <folder>` | Copies the Plugin in `<folder>` into yap's own folder, or updates the installed one of that name. It refuses a Plugin written for an interface this yap doesn't offer. |
| `yap plugin uninstall <name>` | Removes it. |
| `yap plugin list` | Shows what's installed, and what's wrong with a Plugin that can't be opened. |
| `yap plugin open <name> [<file>]` | Opens its Card as a tab on the Card you used last, with the JSON in `<file>` as its input (`null` without one). In a yap Terminal, it opens in that Terminal's window. |
| `yap plugin open <name> [<file>] --wait [--message <text>]` | The same, and prints the Plugin's response as JSON once it responds, and closes the Card. The Agent that ran it shows as blocked meanwhile, with the message. If you close the Card instead, it prints `Closed: …`. If the command ends first, the Card closes. If yap quits, it exits 1. |
| … `--wait --messages` | Also sends the Plugin each line of stdin that is JSON as a message, and prints what the Plugin sends as `{"message":…}` lines. The response is then `{"response":…}`. |

Plugins live in the `plugins` folder of yap's own folder: `~/Library/Application Support/yap` on macOS, and `yap` in `$XDG_STATE_HOME` (else `~/.local/state`) on Linux. A dev build uses `yap-dev`. Installing needs no running yap. A Plugin's Card doesn't come back when yap starts again.

## A Plugin

A folder with three files; nothing else of it is installed or used.

- `plugin.json`: `{ "name": "echo", "interface": 1 }`. The name is lower-case letters, digits, `-` and `_`. `interface` is the version of the interface the Plugin is written for. yap offers `1`, and refuses others.
- `index.html`: the Card's markup and styles. A script written into it doesn't run.
- `plugin.js`: its script. Only this and yap's own script run in the page.

`tests/fixtures/echo` in `crates/yap-core` is a small one that uses everything below.

## The interface

`plugin.js` registers what yap may call, and calls what it needs on `yap`:

```js
yap.register({
  open(input) {},       // draw this: the JSON the command gave
  receive(message) {},  // the command sent a message
  find() {},            // optional: you pressed ⌘F
});
yap.setTitle(text);     // name the tab
yap.send(message);      // send the command a message
yap.respond(response);  // respond to the command; yap closes the Card
```

Inputs, messages and responses are JSON that yap passes on without looking inside. A single one can be about 1 MB at most. Calls to `open` and `receive` that come before `register` wait for it.

## What a Plugin can't do

The page's policy blocks every request (`fetch`, WebSockets, images, frames, `import()`), and WebRTC is removed, as far as a page can: a Plugin that builds a child frame and reaches into it in the same step could still get WebRTC (see ADR 0009). Install only Plugins you trust. The Plugin has no storage, and can't reach yap's page or commands. Its fonts and images are `data:` URLs.

## Keys

Typed keys stay in the Plugin. yap's ⌘ shortcuts (Ctrl+Shift on Linux) still work while the Card has the focus, except the ones that edit text (select all, copy, cut, paste, undo). ⌘F calls `find()`, and does nothing if the Plugin has none.

## Colours

yap sets its Theme's colours as `--yap-*` CSS variables, and its `color-scheme`, on the page's root, and updates them when the Theme changes. A colour's name in kebab case, after `--yap-`, is the variable: `cardBorder` is `--yap-card-border`. [Themes](themes.md) lists them all.

```css
body { background: var(--yap-background); color: var(--yap-text); }
```
