<p align="center"><img src="assets/icon.png" alt="yap's icon" width="128" height="128"></p>

# yap

A terminal for running Claude Code, with plugins.

yap is a terminal for macOS and Linux, built mainly to run Claude Code. Plugins add to it, and [wat](https://github.com/SeverinBuchser/wat) is the first: its Rounds open next to, or over, the tab whose agent asked.

> Status: early. One window per Workspace, with Terminals, Viewers and the History, driven by you and by the Agents running in it, and Plugins that draw Cards of their own ([`docs/plugins.md`](docs/plugins.md)). See [`DESIGN.md`](DESIGN.md) for the plan.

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

## Usage

Open yap, or run `yap .` in a folder to open it as the Workspace. Its Terminals run your login shell in the Workspace root, so start Claude Code in one with `claude`, or type a Prompt in any prompt bar: at a shell's prompt it starts your default Agent with it (`claude`, unless your Settings say otherwise), and while a Program runs it waits in the Terminal's queue.

When you open a Workspace again, yap restores its Layout and its window. Each Terminal starts in the folder it was last in, and Claude Code resumes its Conversation.

### Windows

Each Workspace has a window of its own, with its own Layout and zoom, and a Workspace is open in one window at most. `yap <folder>` or `yap <file>.yap-workspace` opens a new window, or brings forward the one that has it. ⌘O (Ctrl+Shift+O on Linux) asks for a folder, or on macOS a `.yap-workspace` or `.code-workspace` file, and opens it the same way. There's no ⌘N.

A command Agents run in a yap Terminal acts on that Terminal's window. Run elsewhere, `yap open` and `yap history` act on the window whose Workspace holds their path (the one used last if several do), and `yap terminal` on the window used last; a file no Workspace holds opens in the window used last.

`yap open` takes any readable file, not only the Workspace's: a log, a plan in `/tmp`, a note in `~`. Such a file is named by its full path (with `~` for your home folder) and has no Badge. Peek and the paths in a Terminal open them too, and they're watched, saved with the Layout and restored. The Workspace bounds only what yap searches: the Search, ⌘P, Find in the Workspace, the History and Changes; `yap history` of an outside file fails. With no window open, `yap open` opens a window without a Workspace to show the file, with Viewers and Terminals in your home folder, which isn't saved; ⌘O in it opens a Workspace in its place. If yap isn't running, `yap open` starts it, bringing back every window that was open. `yap history` and `yap terminal` with no window open fail: open one with `yap <folder>`.

On macOS, closing the last window leaves yap running until ⌘Q, and clicking its Dock icon then reopens the Workspace whose window closed last, else your home folder. On Linux, closing the last window quits yap. Starting yap from the Dock, Finder or a launcher brings back every window that was open when it quit, each with its Layout and Terminals; a command such as `yap <folder>` opens just that Workspace.

Agents drive yap with the `yap` command, which `yap help` lists:

```sh
yap open src/auth.rs                                  # show a file (any file on disk: /tmp/plan.md, ~/notes.md)
yap history --commit 3f2a9c1                          # the History, with a commit selected
yap open src/auth.rs --wait --message 'Like this?'    # show it, and print your Reply as JSON
yap terminal --run 'npm run dev'                      # a new Terminal running a command
```

```sh
yap save app.yap-workspace                            # save the Workspace as a Workspace file
yap app.yap-workspace                                 # open it
```

A Workspace file lists several Folders, and holds the Workspace's environment variables and settings: see [the guide to Workspace files](docs/workspace-file.md). yap also opens Cursor's and VS Code's `.code-workspace` files.

Your [Settings](docs/settings.md) (the font, its size, the zoom and the default Agent) are in `~/.config/yap/settings.json` (`$XDG_CONFIG_HOME/yap/` on Linux), which ⌘, edits in the Settings Card. ⌘+, ⌘− and ⌘0 zoom the window.

⌘F finds text in the Card you're in, and ⇧⌘F in all files of the Workspace.

### Keys

On Linux, plain Ctrl is the Terminal's and Super the desktop's, so yap's ⌘ is Ctrl+Shift there, and ⇧⌘ adds Alt:

| macOS | Linux | What |
|---|---|---|
| ⌘O | Ctrl+Shift+O | Open a folder in a window |
| ⌘P | Ctrl+Shift+P | Search |
| ⌘F / ⌘G / ⇧⌘G | Ctrl+Shift+F / G / Ctrl+Shift+Alt+G | Find in a Card, next and previous match |
| ⇧⌘F | Ctrl+Shift+Alt+F | Find in the Workspace |
| ⌘D / ⇧⌘D | Ctrl+Shift+D / Ctrl+Shift+Alt+D | Split right / down |
| ⌘C / ⌘V | Ctrl+Shift+C / V | Copy and paste in a Terminal |
| ⌘+ ⌘− ⌘0, ⌘, | Ctrl+Shift+ the same | Zoom, Settings |
| ⌘⌫ | Ctrl+Shift+Backspace | Delete the line in a Terminal |
| ⌘-click | Ctrl+click | Open a path in a new Card, the fan in a prompt bar |

The Settings open in your default text editor (the default app for `text/plain` on Linux, else `xdg-open`). A launcher entry starts yap with the windows open at quit, as the Dock does on macOS, and so does `yap --last`.

A Claude Code started in yap learns these from yap's skill (`/yap:yap`, or `yap agent-help`), and shows its state as a dot on its Terminal (Claude Code 2.1.295 or later).

yap's shell integration (zsh, bash 4+, fish) tells it when a shell waits at its prompt. It's injected without touching your dotfiles.

## Development

Requires Node 24 (see `.nvmrc`) for the Tauri CLI, and Rust (`rust-toolchain.toml` pins the version; rustup installs it automatically). On Linux, install Tauri's [system dependencies](https://tauri.app/start/prerequisites/#linux) first (`libwebkit2gtk-4.1-dev` and `librsvg2-dev` on Ubuntu), and zsh, bash, fish and git, which the tests run.

```sh
npm install
npm run dev     # run the app, reloading on change
npm test        # cargo test --workspace --locked
npm run build   # builds target/release/bundle/macos/yap.app
npm run build -- --no-bundle   # Linux: target/release/yap
npm run link    # puts the dev build on PATH as ~/.local/bin/yap
```

A dev build and an installed yap can't both listen on port 4787: run one of them with `YAP_PORT`.

xterm.js is copied into `ui/vendor/xterm` so the page needs no build step. After changing the `@xterm/*` versions in `package.json`, run `npm install && npm run vendor` and commit the result.

```
ui/                          the page: Cards in a Layout, terminals drawn by xterm.js
crates/yap-core              Sessions, Workspaces, the shell integration and the CLI's endpoint, free of any UI dependency
crates/yap-core/shell        the shell integration scripts for zsh, bash and fish
crates/yap                   the Tauri app and the `yap` CLI, one binary
claude-plugin/               the Claude Code plugin with the yap skill, bundled with the app (carried in the binary on Linux)
install.sh                   installs a release
packaging/                   packages a build as a release asset (with the Linux launcher entry and icons), and tests install.sh
scripts/vendor-xterm.sh      copies xterm.js into ui/vendor
assets/                      the icon and the script that makes its sizes
```

Read [`CODING_STANDARDS.md`](CODING_STANDARDS.md) before you change code, and [`GLOSSARY.md`](GLOSSARY.md) and [`docs/adr/`](docs/adr/) for the terms and decisions.

## License

Licensed under the [MIT license](LICENSE-MIT).
