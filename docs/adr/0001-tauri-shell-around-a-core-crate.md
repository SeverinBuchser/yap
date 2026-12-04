# A thin Tauri shell around a core crate, as in wat

yap is a Tauri 2 app, built like wat (wat's ADR 0001). The window is plain HTML, CSS and JavaScript in `ui/`, and the terminal in it will be xterm.js. Everything that decides something about terminal sessions, PTYs and plugins lives in `yap-core`, which has no Tauri dependency and is tested without a window. The `yap` crate only wires the core to Tauri.

## Considered Options

- **Swift with SwiftTerm**: the most native option, with the least code to write, but nothing shared with wat. See `DESIGN.md`, section 3.
- **Logic in the Tauri crate**: fewer crates, but every test would need Tauri to compile.

## Consequences

- yap reuses wat's stack, conventions and tooling.
- xterm.js and its addons are copied into `ui/vendor/xterm` by `npm run vendor` and committed, so the page keeps wat's "no build step".
