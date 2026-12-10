# Plugins

A Plugin draws one kind of Card. Its **Frontend** is web code that yap runs in a sandbox: it can't start programs, read files or use the network, and does only what the interface below allows. A command opens its Card and waits for what the Plugin responds. A Plugin may also bring a **Backend**: a program yap runs beside each of its Cards, which does what the Frontend can't (see [Backends](#backends)). [ADR 0009](adr/0009-plugins-draw-cards-behind-an-interface.md) says why it looks like this, and [ADR 0013](adr/0013-a-plugin-can-bring-a-backend.md) why Backends do. yap ships [Built-in Plugins](#built-in-plugins), and [wat](https://github.com/SeverinBuchser/wat) will be the first Plugin you install: its Rounds will open as Cards in yap.

You open a Plugin's Card from the Search or ⌘P, by its name, or with `yap plugin open`. One opened from the Search gets `null` as its input, and no command waits on it.

## Commands

| Command | What it does |
|---|---|
| `yap plugin install <folder> [--yes]` | Copies the Plugin in `<folder>` into yap's own folder, or updates the installed one of that name. It refuses a Plugin written for an interface this yap doesn't offer, and one named as a Built-in Plugin. Before installing a Backend it shows its command and asks, and again when an update changes the command; `--yes` doesn't ask. |
| `yap plugin uninstall <name>` | Removes it. A Built-in Plugin can't be removed. |
| `yap plugin list` | Shows the Plugins yap can open, marking Built-in Plugins and each Backend's command, and what's wrong with a Plugin that can't be opened. |
| `yap plugin open <name> [<file>]` | Opens its Card as a tab on the Card you used last, with the JSON in `<file>` as its input (`null` without one). In a yap Terminal, it opens in that Terminal's window. |
| `yap plugin open <name> [<file>] --wait [--message <text>]` | The same, and prints the Plugin's response as JSON once it responds, and closes the Card. The Agent that ran it shows as blocked meanwhile, with the message. If you close the Card instead, it prints `Closed: …`. If the command ends first, the Card closes. If yap quits, it exits 1. |
| … `--wait --messages` | Also sends the Plugin each line of stdin that is JSON as a message, and prints what the Plugin sends as `{"message":…}` lines. The response is then `{"response":…}`. |
| `yap plugin send <name or Card id> <message>` | Sends every Card of that Plugin open in the window, or the one Card, `<message>`: JSON, else a string (`refresh` sends `"refresh"`). It only delivers, and prints nothing. |

Plugins live in the `plugins` folder of yap's own folder: `~/Library/Application Support/yap` on macOS, and `yap` in `$XDG_STATE_HOME` (else `~/.local/state`) on Linux. A dev build uses `yap-dev`. Installing needs no running yap. A Card of a Plugin with a Backend is saved with the Layout and comes back with the input it was opened with; one without a Backend doesn't come back when yap starts again.

## Built-in Plugins

yap ships some Plugins inside itself ([ADR 0014](adr/0014-built-in-plugins-ship-inside-yap.md)), from `plugins/` in its repository. They need no install, can't be uninstalled, and no installed Plugin can take their name.

- **docker**: Docker's containers, grouped by Compose project, with start, stop and restart. It asks Docker every 2 seconds, and says so in its Card when Docker isn't installed or isn't running.

## A Plugin

A folder with three files; nothing else of it is installed or used, unless it has a Backend, which gets the whole folder.

- `plugin.json`: `{ "name": "echo", "interface": 1 }`. The name is lower-case letters, digits, `-` and `_`, and not only digits, which name a Card. `interface` is the version of the interface the Plugin is written for. yap offers `1`, and refuses others. `"backend": ["./backend.sh", "--flag"]` names a Backend: the program and its arguments.
- `index.html`: the Card's markup and styles. A script written into it doesn't run.
- `plugin.js`: its script. Only this and yap's own script run in the page.

`tests/fixtures/echo` in `crates/yap-core` is a small one that uses everything below, and `tests/fixtures/relay` one with a Backend.

## The interface

`plugin.js` registers what yap may call, and calls what it needs on `yap`:

```js
yap.register({
  open(input) {},       // draw this: the JSON the command gave
  receive(message) {},  // the command sent a message
  find() {},            // optional: you pressed ⌘F
});
yap.setTitle(text);     // name the tab
yap.send(message);      // send the command a message (or the Backend, if there's one)
yap.respond(response);  // respond to the command (or the Backend); yap closes the Card
```

Inputs, messages and responses are JSON that yap passes on without looking inside. A single one can be about 1 MB at most. Calls to `open` and `receive` that come before `register` wait for it.

## Backends

A Backend is a program yap runs beside each Card of its Plugin, in the Plugin's folder, with your rights. It starts once the Card's page has loaded, and stops when the Card closes. Exiting with 0 closes the Card; failing leaves it open with the end of its stderr and a Close button.

It talks in JSON lines on its stdin and stdout. With a Backend, the Frontend talks only to it: the Frontend's `send` and `respond` go to the Backend, and its `receive` hears only the Backend. The Backend reads:

```
{"from":"input","message":…}    first: the input the Card was opened with
{"from":"card","message":…}     the Frontend's send(message)
{"from":"respond","message":…}  the Frontend's respond(response); the Card then closes
{"from":"command","message":…}  from the command line: --messages, or yap plugin send
{"from":"closed"}               last: the Card is closing
```

and writes:

```
{"to":"card","message":…}      to the Frontend's receive(message)
{"to":"command","message":…}   to the command waiting on the Card, as {"message":…}; dropped when none waits
{"to":"respond","message":…}   the final response: the waiting command prints it, and the Card closes
{"to":"terminal","message":"…"} a command line: a new Terminal in the Card's window runs it in your shell
```

A `terminal` line from a Card that is closing, or with a blank command line, opens nothing. The command line runs in your login shell, so quote what you put in it ([ADR 0015](adr/0015-a-backend-can-open-a-terminal.md)).

After `closed` its stdin ends. One that hasn't exited a second later gets SIGTERM, and is killed a second after that; what it writes until then still reaches the waiting command. A program named by a path (`./backend.sh`) is in the Plugin's folder; one named by a word is looked up on `PATH`, with `/opt/homebrew/bin`, `/usr/local/bin` and Docker Desktop's `~/.docker/bin` and `/Applications/Docker.app/Contents/Resources/bin` added. `yap` is yap's own binary.

## What a Plugin can't do

The page's policy blocks every request (`fetch`, WebSockets, images, frames, `import()`), and WebRTC is removed, as far as a page can: a Plugin that builds a child frame and reaches into it in the same step could still get WebRTC (see ADR 0009). Install only Plugins you trust. The Frontend has no storage, and can't reach yap's page or commands. A Backend can do anything you can: that's why installing one asks. Its fonts and images are `data:` URLs.

## Keys

Typed keys stay in the Plugin. yap's ⌘ shortcuts (Ctrl+Shift on Linux) still work while the Card has the focus, except the ones that edit text (select all, copy, cut, paste, undo). ⌘F calls `find()`, and does nothing if the Plugin has none.

## Colours

yap sets its Theme's colours as `--yap-*` CSS variables, and its `color-scheme`, on the page's root, and updates them when the Theme changes. A colour's name in kebab case, after `--yap-`, is the variable: `cardBorder` is `--yap-card-border`. [Themes](themes.md) lists them all.

```css
body { background: var(--yap-background); color: var(--yap-text); }
```
