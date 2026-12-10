<p align="center"><img src="assets/icon.png" alt="yap's icon" width="128" height="128"></p>

# yap

A terminal for running Claude Code, with plugins.

yap is a macOS terminal built mainly to run Claude Code. Plugins add to it, and [wat](https://github.com/SeverinBuchser/wat) is the first: its Rounds open next to, or over, the tab whose agent asked.

> Status: early. One window per Workspace, with Terminals, Viewers and the History, driven by you and by the Agents running in it. No plugins yet. See [`DESIGN.md`](DESIGN.md) for the plan.

## Install

On macOS (Apple Silicon or Intel), install yap by hand from [GitHub Releases](https://github.com/SeverinBuchser/yap/releases). Download the `aarch64-apple-darwin` (Apple Silicon) or `x86_64-apple-darwin` (Intel) zip and `SHA256SUMS`, and check the zip:

```sh
shasum -a 256 -c --ignore-missing SHA256SUMS
```

The zip holds `yap.app`, with the Claude Code plugin inside. Unzip it, move it to `~/Applications`, and link the binary inside the bundle onto your `PATH`, so the CLI and the app stay one binary:

```sh
mkdir -p ~/Applications ~/.local/bin
mv yap.app ~/Applications/
ln -sf ~/Applications/yap.app/Contents/MacOS/yap ~/.local/bin/yap
```

`~/.local/bin` must be on your `PATH`. Check the install with `yap --version`.

The app isn't signed with an Apple Developer ID or notarized, so Gatekeeper blocks a copy downloaded in a browser on first launch ("yap can't be opened" or "is damaged"). Clear the quarantine flag once:

```sh
xattr -dr com.apple.quarantine ~/Applications/yap.app
```

Alternatively, try to open it once, then choose **Open Anyway** in System Settings > Privacy & Security.

To build from source instead, see [Development](#development).

## Usage

Open yap, or run `yap .` in a folder to open it as the Workspace. Its Terminals run your login shell in the Workspace root, so start Claude Code in one with `claude`, or type a Prompt in any prompt bar: at a shell's prompt it starts your default Agent with it (`claude`, unless your Settings say otherwise), and while a Program runs it waits in the Terminal's queue.

When you open a Workspace again, yap restores its Layout and its window. Each Terminal starts in the folder it was last in, and Claude Code resumes its Conversation.

Agents drive yap with the `yap` command, which `yap help` lists:

```sh
yap open src/auth.rs                                  # show a file
yap history --commit 3f2a9c1                          # the History, with a commit selected
yap open src/auth.rs --wait --message 'Like this?'    # show it, and print your Reply as JSON
yap terminal --run 'npm run dev'                      # a new Terminal running a command
```

```sh
yap save app.yap-workspace                            # save the Workspace as a Workspace file
yap app.yap-workspace                                 # open it
```

A Workspace file lists several Folders, and holds the Workspace's environment variables and settings: see [the guide to Workspace files](docs/workspace-file.md). yap also opens Cursor's and VS Code's `.code-workspace` files.

Your [Settings](docs/settings.md) (the font, its size, the zoom and the default Agent) are in `~/.config/yap/settings.json`, which ⌘, opens. ⌘+, ⌘− and ⌘0 zoom the window.

⌘F finds text in the Card you're in, and ⇧⌘F in all files of the Workspace.

A Claude Code started in yap learns these from yap's skill (`/yap:yap`, or `yap agent-help`), and shows its state as a dot on its Terminal (Claude Code 2.1.295 or later).

yap's shell integration (zsh, bash 4+, fish) tells it when a shell waits at its prompt. It's injected without touching your dotfiles.

## Development

Requires Node 24 (see `.nvmrc`) for the Tauri CLI, and Rust (`rust-toolchain.toml` pins the version; rustup installs it automatically).

```sh
npm install
npm run dev     # run the app, reloading on change
npm test        # cargo test --workspace --locked
npm run build   # builds target/release/bundle/macos/yap.app
npm run link    # puts the dev build on PATH as ~/.local/bin/yap
```

A dev build and an installed yap can't both listen on port 4787: run one of them with `YAP_PORT`.

xterm.js is copied into `ui/vendor/xterm` so the page needs no build step. After changing the `@xterm/*` versions in `package.json`, run `npm install && npm run vendor` and commit the result.

```
ui/                          the page: Cards in a Layout, terminals drawn by xterm.js
crates/yap-core              Sessions, Workspaces, the shell integration and the CLI's endpoint, free of any UI dependency
crates/yap-core/shell        the shell integration scripts for zsh, bash and fish
crates/yap                   the Tauri app and the `yap` CLI, one binary
plugin/                      the Claude Code plugin with the yap skill, bundled with the app
packaging/                   packages a build as a release asset
scripts/vendor-xterm.sh      copies xterm.js into ui/vendor
assets/                      the icon and the script that makes its sizes
```

Read [`CODING_STANDARDS.md`](CODING_STANDARDS.md) before you change code, and [`GLOSSARY.md`](GLOSSARY.md) and [`docs/adr/`](docs/adr/) for the terms and decisions.

## License

Licensed under the [MIT license](LICENSE-MIT).
