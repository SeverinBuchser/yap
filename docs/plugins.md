# Plugins

A Plugin draws one kind of Card in yap's window. An Agent, a script or you open it with an input, and it can answer with a response: a question with buttons, a dashboard, a list that runs commands. This guide shows how to write one. The references hold every detail:

| Reference | What's in it |
|---|---|
| [`plugin.json`](plugins/manifest.md) | The manifest: name, interface, Backend, prompt bar, Actions, settings |
| [The Frontend](plugins/frontend.md) | `yap.register`, `yap.setHead`, `yap.respond` and the rest of the `yap` object; the page's rules, colours and keys |
| [The Backend](plugins/backend.md) | The JSON lines a Backend reads and writes, its life, and its environment |
| [Commands](plugins/commands.md) | `yap plugin install`, `list`, `open`, `send` and `uninstall`, and what they print |
| [`yap.d.ts`](plugins/yap.d.ts) | Type declarations for the `yap` object, for your editor |
| [Examples](plugins/examples/) | `pick`, which has only a Frontend, and `scripts`, which has a Backend. yap's tests install and run both |

[ADR 0009](adr/0009-plugins-draw-cards-behind-an-interface.md) says why Plugins look like this, [ADR 0013](adr/0013-a-plugin-can-bring-a-backend.md) why they can bring a Backend, and [ADR 0017](adr/0017-plugins-add-actions-to-other-cards.md) why they add Actions.

## How a Plugin works

A Plugin is a folder with up to two halves:

- Its **Frontend** is a web page, `index.html` and `plugin.js`, that yap runs in a sandbox inside the Card. It can't start programs, read files or use the network. It talks to yap only through the `yap` object that yap puts in the page.
- Its optional **Backend** is a program that yap starts beside each of its Cards. It runs with your rights, so it does what the Frontend can't. It talks in JSON lines on its stdin and stdout.

```
                      input ──▶                         ──▶ input, workspace, messages
yap plugin open ────────────── yap ◀──▶ Frontend (page) ◀──▶ Backend (program, optional)
   --wait     ◀── response ───      ◀── send, respond ──
```

Something opens a Card with an **input**, which is any JSON. `yap plugin open <name> --input '…'` does it, and so do the Search, ⌘P and an Action on another Card. yap calls the Frontend's `open(input)`. The Frontend and the command, or the Frontend and its Backend, then exchange **messages**. The Card ends with a **response**, which a command that runs `--wait` prints as JSON. yap passes inputs, messages and responses on without looking inside them.

Without a Backend, the Frontend talks to the command that opened the Card. With one, it talks only to its Backend, which talks to the command.

## Your first Plugin

A Plugin that asks a yes-or-no question and responds with the answer. Make a folder `ask` with three files.

`plugin.json` names the Plugin and the interface it's written for:

```json
{ "name": "ask", "interface": 1 }
```

`index.html` holds the markup and styles. The `--yap-*` variables are the Theme's colours, so the Card looks like yap's own, in light and dark:

```html
<!doctype html>
<html>
<head>
<style>
  body { margin: 0; padding: 14px; font: 13px system-ui; color: var(--yap-text); background: var(--yap-background); }
  button { font: inherit; color: inherit; background: var(--yap-raised); border: 1px solid var(--yap-border); border-radius: 5px; padding: 4px 12px; }
</style>
</head>
<body>
<h3 id="question"></h3>
<button id="yes">Yes</button> <button id="no">No</button>
</body>
</html>
```

`plugin.js` is the page's only script. It registers what yap may call, then calls `yap` to act:

```js
yap.register({
  open(input) {
    document.getElementById("question").textContent = input?.question ?? "Yes or no?";
    yap.setTitle("Ask");
  },
  receive(message) {},
});
document.getElementById("yes").onclick = () => yap.respond({ answer: true });
document.getElementById("no").onclick = () => yap.respond({ answer: false });
```

Install it and open its Card from a Terminal. `--wait` holds until you click, then prints the response:

```sh
$ yap plugin install ./ask
$ yap plugin open ask --wait --input '{"question":"Ship it?"}'
{"answer":true}
```

If you close the Card instead, the command prints `Closed: …`. Both end with exit code 0, so a script reads the first line to tell them apart.

That's a whole Plugin. An Agent such as Claude Code can now ask you questions with it. Tell it the command in a skill or in `CLAUDE.md`.

## Making it better

- **Name the tab** with `yap.setTitle(text)`.
- **Put controls in the Card's top bar** with `yap.setHead(items)`: buttons, a menu, a switch, a filter or a note. yap draws them as it draws its own, and calls your `head(id, value)` when you use one. See [the top bar](plugins/frontend.md#the-top-bar).
- **Answer ⌘F** with a `find()` handler.
- **Talk while the Card is open.** `yap.send(message)` sends the waiting command a message. A command run with `--messages` prints each message as a line and sends each JSON line of its stdin to your `receive(message)`. `yap plugin send <name> <message>` reaches every Card of the Plugin in the window.
- **Open files** of the Workspace in a Viewer with `yap.openFile({ root, path })`.
- **Colour code** as yap's Viewers do with `yap.highlight(text, path)`, and **draw Markdown** as they do with `yap.markdown(text)`.
- **Take Prompts and Replies.** With `"promptBar": true`, yap puts its prompt bar under the Card. `yap.reference(…)` adds what you select to the next Prompt or Reply. See [References](plugins/frontend.md#references).
- **Add a button to other Cards.** An [Action](plugins/manifest.md#actions) puts a button on another kind of Card's top bar, for example on every Viewer, that opens your Card on what that Card shows.

[`examples/pick`](plugins/examples/pick) uses most of these. It asks a question with several answers and puts a switch, a filter and a Skip button in its top bar.

## Adding a Backend

The Frontend can't read a file, run `git` or keep anything after its Card closes. When your Plugin needs to do that, give it a Backend: name a program in `plugin.json`.

```json
{ "name": "scripts", "interface": 1, "backend": ["node", "backend.mjs"] }
```

yap starts the program in the Plugin's folder once the Card's page has loaded, and stops it when the Card closes. It reads one JSON object per line on stdin and writes one per line on stdout:

```
read:   {"from":"input","message":null}
read:   {"from":"waiting","message":false}
read:   {"from":"workspace","message":{"root":"/src/app","places":[{"root":"/src/app","name":"app",…}]}}
write:  {"to":"card","message":{"places":[…]}}            → the Frontend's receive(message)
read:   {"from":"card","message":{"run":{"root":"/src/app","script":"dev"}}}   ← the Frontend's send(message)
write:  {"to":"terminal","message":"cd '/src/app' && npm run 'dev'"}           → a new Terminal runs it
read:   {"from":"closed"}
```

[`examples/scripts`](plugins/examples/scripts) is this Plugin. It lists the npm scripts of each Place of the Workspace and runs the one you choose in a new Terminal. Its Backend is about 60 lines of Node. A Backend can be written in any language that reads and writes lines; [the Backend reference](plugins/backend.md#in-other-languages) has the same loop in shell and in Python.

Installing a Plugin with a Backend shows its command and asks first, because it runs with your rights. A Card of a Plugin with a Backend is saved with the Layout and comes back, with its input, when yap starts again.

## Developing a Plugin

- **Reinstall to update.** `yap plugin install ./ask` again replaces the installed copy. yap reads a Plugin when it opens a Card, so close the Card and open it again to see the change. A Plugin under development is easiest to open with `yap plugin open <name>` from a Terminal in yap.
- **Check it.** `yap plugin list` lists every Plugin, and says what's wrong with one that can't be opened: a bad `plugin.json`, a missing file, or an interface this yap doesn't offer.
- **Inspect the page.** In a debug build of yap (`npm run dev` in yap's repository), right-click the window and choose **Inspect Element**. The Web Inspector shows each Plugin's page as an `iframe`, with its console. An exception in your `open`, `receive`, `find` or `head` is logged there as `yap: the Plugin failed: …`, and the Card carries on.
- **Watch the Backend.** When a Backend fails, its Card shows how it ended and the end of its stderr, so log to stderr. A line on stdout that isn't one yap knows goes to yap's own stderr, and the Backend carries on. Test a Backend without yap by typing lines to it:

  ```sh
  cd scripts && printf '%s\n' '{"from":"input","message":null}' '{"from":"waiting","message":false}' \
    '{"from":"workspace","message":{"root":".","places":[{"root":".","name":"app"}]}}' | node backend.mjs
  ```

- **Bundle.** yap runs only `plugin.js` and the HTML of `index.html`. A `<script>` in `index.html` doesn't run, and the page can't load files, so `import` and `<link rel="stylesheet">` don't work. Build a Plugin written with a framework or in TypeScript into one classic script, for example with `esbuild src/main.ts --bundle --format=iife --outfile=plugin.js`. Inline images and fonts as `data:` URLs. A Backend may use the rest of its folder, which installing copies whole.
- **Type-check.** Point your editor at [`yap.d.ts`](plugins/yap.d.ts), with `/// <reference path="yap.d.ts" />` at the top of `plugin.js` or in a `jsconfig.json`, for completion and checks on every `yap` call. Annotate a top bar built up in steps as `/** @type {Yap.HeadItem[]} */`, as `examples/pick` does, so each item's `kind` keeps its literal type. yap's CI checks both examples this way (`npm run check:plugins`, with `docs/plugins/tsconfig.json`).

## Built-in Plugins

yap ships some Plugins inside itself ([ADR 0014](adr/0014-built-in-plugins-ship-inside-yap.md)), from `plugins/` in its repository. They need no install and can't be uninstalled, and no installed Plugin can take their name. They're written against the same interface as yours, so they're examples too.

- **docker**: Docker's containers, grouped by Compose project, with start, stop and restart, a shell in a running container in a new Terminal, and a button to copy each name and ID. It asks Docker every 2 seconds. Its Card says so when Docker isn't installed or isn't running.
- **history**: the History ([ADR 0016](adr/0016-the-history-is-a-built-in-plugin.md)). It shows the commits of one checkout in the Workspace, newest first, with the uncommitted Changes on top and the files each commit changed, which unfold into diffs. Its input is `{"root":…,"path":…,"commit":…}`, each optional:
  - `root` is the checkout. Without it, the History shows the checkout that holds `path`, or else the Workspace root's.
  - `path` is a file to narrow it to: absolute, or relative to the checkout, or else to the Workspace root.
  - `commit` is a commit to select: a hash, a branch or `HEAD`.

  It has a prompt bar, and Reference adds a commit to it. Its Action on a Viewer of a file in git shows that file's History, in the History that's open if there is one. `yap plugin send history '{"show":{…}}'`, with the same fields, shows something else in the open History. It looks for new commits and Changes every 4 seconds, and reads git only in the Workspace's checkouts.
- **issues**: the Issues of one repository of the Workspace at a time, on its Forge, GitHub or GitLab ([ADR 0022](adr/0022-the-issues-plugin-reads-through-gh-and-glab.md)), read through `gh` or `glab`, which keep your sign-in. The list shows each open or closed Issue's number, title, labels, assignee and comment count; clicking a label narrows the list to it. An opened Issue shows who opened it and when, its body and its comments, and ‹ or Esc goes back. ⌘F is the Card's Find, which narrows the list by title or number. Each Issue can be added to a Prompt or Reply as a Reference, which names it without its body or comments, opened in the browser, or have its link copied. Its input is `{"repo":…,"state":…,"label":…,"number":…,"pick":…}`, each optional:
  - `repo` is `owner/repo`, or the root of a Place. Without it, the Card shows the Workspace root's repository, or else the first.
  - `state` is `open` (the default) or `closed`.
  - `label` is a label to narrow the list to.
  - `number` is an Issue to open, as soon as the Forge is ready.
  - `pick` says a command waits: each Issue gets a Pick button, and the command prints the picked one as `{"forge","host","repo","number","title","url"}`.

  The repository is the one its git remote names (`origin`, else the first). It asks the Forge when its Card opens, when you change the repository, Open or Closed or the label, when you use Refresh, when a sign-in or install ends, when the Workspace loses the repository shown, and when `issues.forges` changes what the shown host is, never on a timer. It lists 100 Issues at most. Its Card says so when the CLI isn't installed or isn't signed in, or neither CLI knows the host, and offers to install it or sign in, in a Terminal. Without a package manager it knows (Homebrew, apt, dnf or pacman), it shows the CLI's install page as a link to copy. It asks again once that Terminal's command ends, and its Ask again button does so where yap can't hear that. Its one setting is [`issues.forges`](settings.md#issuesforges).

## Where Plugins live

Installed Plugins are in the `plugins` folder of yap's own folder:

- On macOS: `~/Library/Application Support/yap/plugins`
- On Linux: `$XDG_STATE_HOME/yap/plugins`, where `XDG_STATE_HOME` defaults to `~/.local/state`

A dev build uses `yap-dev` in place of `yap`. Each Plugin is a folder named after it. Installing needs no running yap, and doesn't copy the source folder's `.git`. Without a Backend, only the three files are kept.

## What a Plugin can't do

The page's policy blocks every request: `fetch`, WebSockets, images, frames and `import()`. yap removes WebRTC as far as a page can. A Plugin that builds a child frame and reaches into it in the same step could still get WebRTC (see ADR 0009). The Frontend has no storage, and can't reach yap's page or commands. A Backend can do anything you can, which is why installing one asks first. Install only Plugins you trust.
