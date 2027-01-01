<p align="center"><img src="assets/icon.png" alt="yap's icon" width="128" height="128"></p>

# yap

A terminal for running Claude Code, with Plugins.

yap is a terminal for macOS and Linux, built mainly to run Claude Code. Your Terminals sit in one window beside the files and commits the Agents in them are working on, so you read what an Agent wrote, point it at the lines you mean, and answer it, without leaving the window. Plugins draw Cards of their own in it, and may bring a Backend, a program that runs beside each of their Cards. yap ships one, a list of Docker's containers. wat, [an agent-first questioning app](https://github.com/SeverinBuchser/wat), will be the next, so a Round an Agent asks opens as a Card beside it; wat doesn't ship its Plugin yet.

```
you ──Prompts, Replies──▶ yap (window) ──▶ Terminal ──▶ Agent (Claude Code)
you ◀──Cards: files, History, Plugins── yap ◀──── `yap` CLI ◀──── Agent
```

> Status: early. See [`DESIGN.md`](DESIGN.md) for the plan.

## Install

On Linux (x86_64 or arm64) or macOS (Apple Silicon or Intel):

```sh
curl -fsSL https://raw.githubusercontent.com/SeverinBuchser/yap/main/install.sh | bash
```

It installs the latest stable release from [GitHub Releases](https://github.com/SeverinBuchser/yap/releases), after checking it against the release's `SHA256SUMS`, and never asks for sudo. To install a given release, pre-releases included, name its tag: `curl -fsSL … | YAP_VERSION=v0.1.0-rc.1 bash`. Run it again to replace the install in place.

There's one binary: it is both the `yap` CLI that agents call and the yap app. The script puts it here:

- **Linux**: `~/.local/bin/yap`, and under your data home (`$XDG_DATA_HOME`, `~/.local/share` by default) the `applications/yap.desktop` launcher entry and the icon in `icons/hicolor/`.
- **macOS**: `~/Applications/yap.app`, and a `~/.local/bin/yap` symlink to the binary inside it, so the CLI and the app stay one binary. The script clears the Gatekeeper quarantine flag.

`~/.local/bin` must be on your `PATH`, both for agents and for the Linux launcher entry, which runs `yap --last`. The script prints the line to add when it isn't, and warns when another `yap` (Homebrew has a transcription tool by that name) comes first; it doesn't edit your shell's startup files. It also warns when yap is running, and never quits it: quit it yourself, so the next `yap` command starts the new one.

Check the install with `yap --version`.

### Requirements on Linux

Ubuntu 24.04 or newer (the binary is built on it, so it needs glibc 2.39 or newer), on Wayland or X11, with WebKitGTK 4.1: `libwebkit2gtk-4.1-0` on Debian and Ubuntu. The shell integration works with zsh, bash 4+ and fish. Without `SHELL`, a Terminal starts the login shell your user account records, and `/bin/sh` only when there is none.

### Installing by hand

Download the asset for your machine and `SHA256SUMS` from [GitHub Releases](https://github.com/SeverinBuchser/yap/releases). Check it (`sha256sum -c --ignore-missing SHA256SUMS` on Linux):

```sh
shasum -a 256 -c --ignore-missing SHA256SUMS
```

#### Linux

The `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu` tarballs each hold the `yap` binary, the `yap.desktop` launcher entry and the `icons/hicolor` tree with the icon. Install them to the same places the script does, so that self-update can replace them later:

```sh
tar -xzf yap-*.tar.gz && cd yap-v*/
data=${XDG_DATA_HOME:-~/.local/share}
mkdir -p ~/.local/bin "$data/applications"
install -m 755 yap ~/.local/bin/yap
install -m 644 yap.desktop "$data/applications/"
cp -R icons/hicolor "$data/icons/"
```

#### macOS

The `aarch64-apple-darwin` (Apple Silicon) and `x86_64-apple-darwin` (Intel) zips each hold `yap.app`, with the Claude Code plugin inside. Install it to the same places the script does. Unzip it, move it to `~/Applications`, and link the binary inside the bundle onto your `PATH`:

```sh
mkdir -p ~/Applications ~/.local/bin
mv yap.app ~/Applications/
ln -sf ~/Applications/yap.app/Contents/MacOS/yap ~/.local/bin/yap
```

The app isn't signed with an Apple Developer ID or notarized, so Gatekeeper blocks a copy downloaded in a browser on first launch ("yap can't be opened" or "is damaged"). Clear the quarantine flag once:

```sh
xattr -dr com.apple.quarantine ~/Applications/yap.app
```

Alternatively, try to open it once, then choose **Open Anyway** in System Settings > Privacy & Security.

To build from source instead, see [Development](#development).

### Permissions on macOS

When a program in a Terminal asks for something macOS protects, such as the microphone for Claude Code's `/voice`, macOS asks you whether yap may use it, and lists yap under System Settings > Privacy & Security. Your answer then counts for every program you run in yap. Because yap isn't signed with an Apple Developer ID, macOS may forget it after an update and ask again.

## Updating

yap looks for a newer release at launch and then once a day. When there is one, it shows a notice at the foot of the window with an **Install** button, and sends one system notification per version. On macOS the yap menu offers the same: **Check for Updates…**, then **Install yap X.Y.Z**, then **Restart to Run yap X.Y.Z**. A stable install is offered stable releases only; a pre-release install is offered the newest release of either kind. On Linux, whose menu bar holds only the File menu, the notice is where an update is offered. Only the app checks: the commands Agents run never do.

Installing checks the download against the release's `SHA256SUMS`, then replaces the install the running binary belongs to: on Linux the binary, with its launcher entry and icons in your data home; on macOS the `yap.app` bundle. An install yap can't write to is refused, and the message points to `install.sh`. From a terminal, `yap update` does the same install, then tells a running app, whose menu or notice offers the restart.

Restarting happens only when you choose it. If a Terminal runs a Program or a working Agent, yap asks first, and names them: "Terminal 2 (claude, working) and Terminal 3 (npm run dev) will stop." Otherwise it restarts at once. After a restart, Claude Code's Conversations resume; other Programs end, and an Agent waiting with `--wait` gets exit 1.

To turn the daily check off, set `checkForUpdates` to `false` in your [Settings](docs/settings.md). A debug build never checks or installs: it has no update items, and `yap update` says it's a dev build.

## Usage

Open yap, or run `yap .` in a folder to open it as the Workspace. Its Terminals run your login shell in the Workspace root, so start Claude Code in one with `claude`, or type a Prompt in any prompt bar: at a shell's prompt it starts your default Agent with it (`claude`, unless your Settings say otherwise), and while a Program runs it waits in the Terminal's queue.

When you open a Workspace again, yap restores its Layout and its window. Each Terminal starts in the folder it was last in, and Claude Code resumes its Conversation.

### A tour of the window

Everything in the window is a **Card**: a Terminal, a Viewer showing one file, the History, a Search, the Find Card, the Settings Card, or a Plugin's Card. The window starts with one Terminal.

- **Splits and Stacks.** The split button in a Card's top bar fans out three choices: split right (⌘D), split down (⇧⌘D) and add to the Stack. Each adds a Search, which turns into what you pick. Drag a Card by its top bar or its tab to move it: the Card under the pointer shows five pictures, its four sides and its middle (its Stack, where Cards are tabs), and the window's edges four more, to put it beside everything. Over a picture, outlines show where each Card would end up. A Split folds into a Stack while its Cards don't fit, and unfolds when they do again, so shrinking the window never loses your Layout.
- **The Search and ⌘P.** A Search is a Card with a field over the Workspace's files and the other Cards it can open: the History, the Find Card, a new Terminal, and the Plugins' Cards. Type part of a name (`c/file` narrows to a Folder's Badge), press Tab to choose where to look, and pick a result to replace the Search with it. ⌘P opens the same results over the window instead.
- **Commands.** Type `>` first in ⌘P, or press ⇧⌘P, to search and run what yap does by name, such as **Reload the Workspace's environment**, with its key beside it ([ADR 0019](docs/adr/0019-commands-run-from-p.md)). The list holds the Commands that apply to the Card with Focus, those you ran recently first.
- **Viewers.** A Viewer shows one file in its modes (the rendered view, the source, and its Change), with its own back and forward, and reloads when the file changes on disk. Tab switches the mode, the arrow keys go back and forward, and Esc closes it. Click a path in a Terminal, or ⌘-click a link, to open it in a Card.
- **Where Cards open.** A Card you don't place yourself opens at its **Home**: a tab beside the Card you used last that isn't a Terminal (a Terminal goes beside the Terminal used last). It never covers the Card it was opened from, such as the Terminal whose Agent ran `yap open`, or a Card an Agent waits on, and with no place left it splits that Card in half on its long side. A Card a command opens takes Focus only when the command waits; otherwise its place flashes an outline. A file opened only to look at it (a click on a path, ⌘P, the Search, the History) opens in the **Loose Viewer**, its name in italics, which the next such file replaces. Double-click its tab, follow a link in it, drag it, or press ⌘K ⏎ to keep it ([ADR 0018](docs/adr/0018-new-cards-open-in-a-home.md)).
- **The prompt bar and the Target.** At the foot of a Viewer, the History, or a Plugin's Card that asks for one, the prompt bar sends a Prompt to the **Target**: the Terminal you used last, or the one you picked in the bar. Select lines, quote text, or pick a commit to add References to it. At a shell's prompt, a Prompt starts your default Agent with it; while a Program runs, it waits in the Terminal's Queue. Click the Target, or press ⌘⏎, to pick where Prompts go: any Terminal, by its title and folder, or a new Terminal right or below the Card. Marking a Terminal in that list outlines its Card, even on a hidden tab.
- **Peek.** Hover a path in a Terminal for a moment and a small preview of the file appears. Click it to pin it; Space or ⤢ opens it as a Viewer, and Esc closes it.
- **The History.** The commits of one checkout (a repository, a submodule or a Worktree), newest first, with the uncommitted Changes on top and the files each commit changed, which unfold into diffs. Narrowed to one file, it's that file's commits. Tab switches between Commits, Changes and Both, the arrow keys go through the commits, ⇧↑ and ⇧↓ through a commit's files, and ⏎ shows a commit's Changes. It's a Built-in Plugin, `history`, so `yap plugin open history` opens it ([docs/plugins.md](docs/plugins.md)).
- **Find.** ⌘F finds text in the Card you're in, a Terminal, Viewer or the History; Enter or ⌘G go to the next match, with Shift or ⇧⌘G to the previous. In a Plugin's Card, ⌘F calls the Plugin's own `find()`, if it has one. ⇧⌘F opens the Find Card, which finds text in all files of the Workspace.
- **A Plugin's Card.** A Plugin draws it, in a sandbox. Open one from the Search or ⌘P by the Plugin's name, or with `yap plugin open`; see [Plugins](#plugins).
- **The Settings Card.** ⌘, opens it: each Setting has a control, in two scopes, **You** and **This Workspace**. See [the guide to Settings](docs/settings.md).
- **Agents' state.** A Claude Code started in yap shows its state as a dot on its Terminal (Claude Code 2.1.295 or later): idle, working, blocked, done or error. A waiting Agent also marks the Card it waits on.

yap's shell integration (zsh, bash 4+, fish) tells it when a shell waits at its prompt. It's injected without touching your dotfiles.

### Windows

Each Workspace has a window of its own, with its own Layout and zoom, and a Workspace is open in one window at most. `yap <folder>` or `yap <file>.yap-workspace` opens a new window, or brings forward the one that has it. The File menu (on Linux, in the window's own menu bar) does the same from the window:

- **Open…** (⌘O) asks for a folder, or on macOS a `.yap-workspace` or `.code-workspace` file, and opens it the same way.
- **Open File…** (⇧⌘O) asks for any file: a Workspace file opens as a Workspace, any other file as a Viewer in the window.
- **Add Folder to Workspace…** adds a folder to the Workspace file, saving the Workspace as one first if it has none.
- **Save Workspace As…** (⇧⌘S) saves the Workspace as a Workspace file, as `yap save` does; the window then belongs to it.

There's no ⌘N.

A command Agents run in a yap Terminal acts on that Terminal's window. Run elsewhere, `yap open` acts on the window whose Workspace holds its path (the one used last if several do), and `yap terminal` on the window used last; a file no Workspace holds opens in the window used last.

`yap open` takes any readable file, not only the Workspace's: a log, a plan in `/tmp`, a note in `~`. Such a file is named by its full path (with `~` for your home folder) and has no Badge. Peek and the paths in a Terminal open them too, and they're watched, saved with the Layout and restored. The Workspace bounds only what yap searches: the Search, ⌘P, Find in the Workspace, the History and Changes; the History of an outside file says it's outside. With no window open, `yap open` opens a window without a Workspace to show the file, with Viewers and Terminals in your home folder, which isn't saved; ⌘O in it opens a Workspace in its place. If yap isn't running, `yap open` starts it, bringing back every window that was open. `yap terminal` with no window open fails: open one with `yap <folder>`.

On macOS, closing the last window leaves yap running until ⌘Q, and clicking its Dock icon then reopens the Workspace whose window closed last, else your home folder. On Linux, closing the last window quits yap. Starting yap from the Dock, Finder or a launcher brings back every window that was open when it quit, each with its Layout and Terminals; a command such as `yap <folder>` opens just that Workspace.

Agents drive yap with the `yap` command, which `yap help` lists:

```sh
yap open src/auth.rs                                  # show a file (any file on disk: /tmp/plan.md, ~/notes.md)
yap plugin open history --input '{"commit":"3f2a9c1"}' # the History, with a commit selected
yap open src/auth.rs --wait --message 'Like this?'    # show it, and print your Reply as JSON
yap terminal --run 'npm run dev'                      # a new Terminal running a command
```

```sh
yap save app.yap-workspace                            # save the Workspace as a Workspace file
yap app.yap-workspace                                 # open it
```

A Workspace file lists several Folders, and holds the Workspace's environment variables and settings: see [the guide to Workspace files](docs/workspace-file.md). yap also opens Cursor's and VS Code's `.code-workspace` files.

Your [Settings](docs/settings.md) (the font, its size, the zoom, the default Agent, the Theme and whether yap looks for updates) are in `~/.config/yap/settings.json` (`$XDG_CONFIG_HOME/yap/` on Linux), which the Settings Card edits. ⌘+, ⌘− and ⌘0 zoom the window. yap comes with two Themes, Aura Dark and Aura Light, and follows the system's light or dark mode if you ask it to; [the guide to Themes](docs/themes.md) says how to write your own.

### Plugins

A Plugin draws one kind of Card. Its Frontend is web code that yap runs in a sandbox, installed in yap's own folder. It may bring a Backend: a program yap runs beside each of its Cards, with your rights, so installing one asks first. A Card of a Plugin with a Backend comes back with the Layout.

```sh
yap plugin install ./pick       # copy a Plugin in (or update it); --yes installs a Backend without asking
yap plugin list                 # the Plugins yap can open, built in or installed, with each Backend's command
yap plugin open pick question.json --wait   # open its Card, and print its response as JSON
yap plugin open pick question.json --wait --messages   # also pass each JSON line of stdin to the Plugin, and print what it sends
yap plugin send docker refresh  # send every Card of a Plugin in the window (or one Card, by its id) a message
yap plugin uninstall pick
```

yap ships **Built-in Plugins**, which need no install and can't be uninstalled. The first is **docker**: Docker's containers, grouped by Compose project, with start, stop and restart, a shell in a running container in a new Terminal, and a button to copy each name and ID.

#### Writing a Plugin

A Plugin is three files: `plugin.json`, `index.html` and `plugin.js`. Write your first one with [the guide to Plugins](docs/plugins.md), then look things up in the references:

- [`plugin.json`](docs/plugins/manifest.md): the name, the interface, the Backend, the prompt bar, Actions and settings.
- [The Frontend](docs/plugins/frontend.md): the `yap` object a Plugin's page calls, its top bar, References, colours and keys. [`yap.d.ts`](docs/plugins/yap.d.ts) declares it for your editor.
- [The Backend](docs/plugins/backend.md): the JSON lines a Backend reads and writes, and its life.
- [Commands](docs/plugins/commands.md): `yap plugin install`, `open`, `send` and the rest, and what they print.
- [Examples](docs/plugins/examples/): `pick` asks you a question, and `scripts` runs the Workspace's npm scripts through a Backend.

### Shortcuts

On Linux, plain Ctrl is the Terminal's and Super the desktop's, so yap's ⌘ is Ctrl+Shift there, and ⇧⌘ adds Alt:

| macOS | Linux | What |
|---|---|---|
| ⌘O | Ctrl+Shift+O | Open a folder in a window |
| ⇧⌘O | Ctrl+Shift+Alt+O | Open a file: a Workspace file as a Workspace, any other as a Viewer |
| ⇧⌘S | Ctrl+Shift+Alt+S | Save the Workspace as a Workspace file |
| ⌘P | Ctrl+Shift+P | Search the files, the History, a Terminal and the Plugins |
| ⇧⌘P | Ctrl+Shift+Alt+P | Search and run a Command |
| ⌘F / ⌘G / ⇧⌘G | Ctrl+Shift+F / G / Ctrl+Shift+Alt+G | Find in a Card (a Plugin's Card calls its `find()`), next and previous match |
| ⇧⌘F | Ctrl+Shift+Alt+F | Find in the Workspace |
| ⌘D / ⇧⌘D | Ctrl+Shift+D / Ctrl+Shift+Alt+D | Split right / down |
| ⌘1 … ⌘8 / ⌘9 | Ctrl+Shift+1 … 8 / 9 | Give Focus to the Card at that place in the Layout / to the last one, showing its tab |
| ⌘L | Ctrl+Shift+L | Put the cursor in the prompt bar of the Card with Focus; Esc leaves it |
| ⌘W / ⇧⌘W | Ctrl+Shift+W / Ctrl+Shift+Alt+W | Close what's open (the ⌘P search, the fan, Peek), else the Card with Focus, which goes to the Card in its place, else the window / Close the window |
| ⌘C / ⌘V | Ctrl+Shift+C / V | Copy and paste in a Terminal |
| ⌘+ ⌘− ⌘0, ⌘, | Ctrl+Shift+ the same | Zoom, Settings |
| ⌘⌫ | Ctrl+Shift+Backspace | Delete the line in a Terminal |
| ⌘⏎ | Ctrl+Shift+Enter | In a prompt bar: pick where Prompts go, a Terminal or a new one |
| ⌘-click | Ctrl+click | Open a path in a new Card |
| ⌘-click | Ctrl+Shift+click | Open a web link in a Terminal in the browser (in a Viewer, a plain click does) |
| ⌘K ⏎ | Ctrl+Shift+K Enter | Keep the Loose Viewer that has Focus |
| Tab, ← →, Esc | the same | In a Viewer: switch mode, back and forward, close |

⌘, opens the Settings Card, where each Setting has a control. Its **Edit settings.json** link opens the file in your default text editor (the default app for `text/plain` on Linux, else `xdg-open`). A launcher entry starts yap with the windows open at quit, as the Dock does on macOS, and so does `yap --last`.

A Claude Code started in yap learns the `yap` commands from yap's skill (`/yap:yap`, or `yap agent-help`).

## Development

Requires Node 24 (see `.nvmrc`) for the Tauri CLI and the tests, and Rust (`rust-toolchain.toml` pins the version; rustup installs it automatically). On Linux, install Tauri's [system dependencies](https://tauri.app/start/prerequisites/#linux) first (`libwebkit2gtk-4.1-dev` and `librsvg2-dev` on Ubuntu), and zsh, bash, fish and git, which the tests run.

```sh
npm install
npm run dev     # run the app, reloading on change
npm test        # cargo test --workspace --locked
npm run check:plugins   # type-check the example Plugins against docs/plugins/yap.d.ts
npm run build   # builds target/release/bundle/macos/yap.app
npm run build -- --no-bundle   # Linux: target/release/yap
npm run link    # puts the dev build on PATH as ~/.local/bin/yap
```

yap logs what goes wrong in its page, such as a Plugin's page that isn't over its Card, in `problems.log` in its own folder: `~/Library/Application Support/yap` on macOS, `yap` in `$XDG_STATE_HOME` (`~/.local/state` by default) on Linux (`yap-dev` for a dev build).

A dev build and an installed yap can't both listen on port 4787: run one of them with `YAP_PORT`.

xterm.js is copied into `ui/vendor/xterm` so the page needs no build step. After changing the `@xterm/*` versions in `package.json`, run `npm install && npm run vendor` and commit the result.

```
ui/                          the page: Cards in a Layout, terminals drawn by xterm.js
ui/js/main.js                starts the page, and does what the Commands do
ui/js/layout.js              the Layout: Cards in Splits and Stacks, dragging, folding
ui/js/drop.js                where a dragged Card drops: the pictures, and outlines of the result
ui/js/keys.js                the platform's keys: ⌘ is Ctrl+Shift on Linux, and running the Command a key is for
ui/js/commands.js            the Commands: every one, with its name and key
ui/js/reload.js              reloading the Workspace's environment in the Terminals, and what it says
ui/js/terminal.js            a Terminal Card, and the Agent state dot
ui/js/viewer.js, render.js   a Viewer Card, and how each kind of file is drawn
ui/js/highlight.js           syntax highlighting, shared with every Plugin's page
plugins/history/             the History, a Built-in Plugin (its Backend: crates/yap-core/src/plugin/history.rs)
ui/js/search.js, palette.js  the Search Card, and ⌘P's search over the window
ui/js/find.js, findcard.js   Find in a Card, and the Find Card for the Workspace
ui/js/promptbar.js           the prompt bar: Target, Prompts, References, Replies
ui/js/peek.js                the Peek over a path in a Terminal
ui/js/settings.js, theme.js  the Settings Card, and applying a Theme
ui/js/plugincard.js          a Plugin's Card, in its sandbox, and its Backend's failure
ui/js/workspace.js           the Workspace as the page knows it: Folders, Badges, Worktrees
ui/js/update.js              the update notice
ui/js/backend.js             every call to the Rust side
ui/js/dom.js, icons.js, picker.js, splitmenu.js   small helpers and widgets, and the split button's fan
crates/yap-core              Sessions, Workspaces, the shell integration and the CLI's endpoint, free of any UI dependency
crates/yap-core/shell        the shell integration scripts for zsh, bash and fish
crates/yap-core/src/plugin   Plugins: installing them, their Cards, Backends, and the Built-in Plugins' Backends
crates/yap                   the Tauri app and the `yap` CLI, one binary
plugins/                     the Built-in Plugins, embedded in the binary (a dev build reads them from here)
claude-plugin/               the Claude Code plugin with the yap skill and status line, bundled with the app (carried in the binary on Linux)
install.sh                   installs a release
packaging/                   packages a build as a release asset (with the Linux launcher entry and icons), and tests install.sh
scripts/vendor-xterm.sh      copies xterm.js into ui/vendor
assets/                      the icon and the script that makes its sizes
```

Read [`CODING_STANDARDS.md`](CODING_STANDARDS.md) before you change code, and [`GLOSSARY.md`](GLOSSARY.md) and [`docs/adr/`](docs/adr/) for the terms and decisions.

## License

Licensed under the [MIT license](LICENSE-MIT).
