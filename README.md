<p align="center"><img src="assets/icon.png" alt="yap's icon" width="128" height="128"></p>

# yap

A terminal for running Claude Code, with plugins.

yap is a macOS terminal built mainly to run Claude Code. Plugins add to it, and [wat](https://github.com/SeverinBuchser/wat) is the first: its Rounds open next to, or over, the tab whose agent asked.

> Status: first working version. One window runs your login shell in Aura Dark, so `claude` runs in it. No tabs or plugins yet. See [`DESIGN.md`](DESIGN.md) for the plan.

## Install

There are no releases yet: build yap from source (see [Development](#development)) and copy the app to `~/Applications`:

```sh
npm run build
ditto target/release/bundle/macos/yap.app ~/Applications/yap.app
```

## Usage

Open yap. Its window runs your login shell, so start Claude Code in it with `claude`.

## Development

Requires Node 24 (see `.nvmrc`) for the Tauri CLI, and Rust (`rust-toolchain.toml` pins the version; rustup installs it automatically).

```sh
npm install
npm run dev     # run the app, reloading on change
npm test        # cargo test --workspace --locked
npm run build   # builds target/release/bundle/macos/yap.app
```

xterm.js is copied into `ui/vendor/xterm` so the page needs no build step. After changing the `@xterm/*` versions in `package.json`, run `npm install && npm run vendor` and commit the result.

```
ui/index.html                the page: the terminal, drawn by xterm.js
crates/yap-core              terminal sessions and the plugin host, free of any UI dependency
crates/yap                   the Tauri app: the window and its shell session
scripts/vendor-xterm.sh      copies xterm.js into ui/vendor
assets/                      the icon and the script that makes its sizes
```

Read [`CODING_STANDARDS.md`](CODING_STANDARDS.md) before you change code, and [`GLOSSARY.md`](GLOSSARY.md) and [`docs/adr/`](docs/adr/) for the terms and decisions.

## License

Licensed under the [MIT license](LICENSE-MIT).
