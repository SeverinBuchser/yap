# Coding standards

How code in this repo is written. They follow wat's standards; where yap differs, it says so. Tooling enforces some of them (see [Enforced by tooling](#enforced-by-tooling)); reviewers check the rest.

Read [`GLOSSARY.md`](GLOSSARY.md) and the ADRs in [`docs/adr/`](docs/adr/) first.

## Architecture

- **Logic lives in `yap-core`.** The `yap` crate is a thin Tauri shell: it shows what the core holds and sends every user action straight back to it. If a function in `crates/yap` decides something about sessions, PTYs or plugins, move it into the core and test it there ([ADR 0001](docs/adr/0001-tauri-shell-around-a-core-crate.md)).
- **Only `crates/yap` depends on Tauri.** The core has no UI dependency at all.
- **Hold locks briefly**, and never block Tauri's main thread on a PTY or the network.

## The page

- **The page renders and collects; the core decides.** Never trust what the page sends without checking it in the core.
- **Plugin content stays sandboxed** (`DESIGN.md`, section 6).

## The `yap` command

- **The yap skill teaches Agents the whole command.** `claude-plugin/skills/yap/SKILL.md` covers every command and option `yap help` lists, and how to use each. A change to the CLI changes the skill in the same commit: a new or renamed command or option, a new output, or a change in what one does. A test fails when `yap help` lists a command or option the skill doesn't mention, but only you can keep what it says true.

## Domain language

- **Use the glossary's terms** in identifiers, doc comments, error messages and output, and capitalise them as the glossary does.
- **A new domain concept goes into `GLOSSARY.md` first** (see `/domain-modeling`), before code names it.

## Modules and visibility

- **Every module starts with a `//!` line** saying what it is, in domain terms.
- **Keep modules private and re-export the API from the crate root.** Make a module `pub` only when its path is part of the API.
- **Use the narrowest visibility that works.** Use `pub(crate)` in the `yap` binary.
- **Split a module when it holds more than one concern.**

## Errors

- **Libraries return typed errors**: a `thiserror` enum at each module boundary. Don't use `anyhow` or `Box<dyn Error>` in `yap-core`.
- **The binary may use `anyhow`** where it chains fallible steps, adding `.context("can't …")` to every call the user's environment can break.
- **Error messages are written for the person who reads them.** Start in lower case, end without a full stop, and when the reader can do something about it, say what.
- **Don't panic on input, environment, disk or network.** `unwrap()` is not allowed in production code. Use `expect("…")` only for an invariant the code itself guarantees, written as the invariant.
- **Recover from a poisoned mutex** with `lock().unwrap_or_else(|e| e.into_inner())`.
- **Best-effort work logs and carries on** with `eprintln!("yap: …")` and a comment saying why it doesn't fail.

## Documentation and comments

- **Document every public type, trait and non-trivial function** with `///`, in domain terms, including edge cases and constraints.
- **Name parameters and code in backticks** in docs and comments.
- **Comments explain why, not what.** Point at the ADR when one exists.
- **Name magic numbers** as a `const` whose doc says why it has that value.

## Style

- **Group imports**: `std`, external crates, then `crate`, `super` and workspace crates, each group separated by a blank line.
- **Prefer early returns and `let … else`** to deep nesting.
- **Prefer plain functions and data to new abstractions.** Add a trait only for a real seam with more than one implementation, or one that tests fake.
- **Borrow what you don't consume.**

## Dependencies

- **Declare every dependency once, in `[workspace.dependencies]`**, and use `{ workspace = true }` in crates. Comment any dependency whose reason isn't obvious.
- **Think twice before adding a dependency**, especially in the core.
- **The Tauri CLI is pinned in `package-lock.json`**, and Node in `.nvmrc`. Upgrade Tauri's crates and its CLI together.

## Tests

- **Test through the seams, not through private functions.** No `#[cfg(test)]` unit tests: each behaviour is pinned through a public interface, in a crate's `tests/` folder. Add seams here as they appear:
  - **Seam A**: the core in-process, in `crates/yap-core/tests`, with real PTYs, real zsh with the shell integration, and a fake `claude` script.
  - **Seam B**: the CLI's endpoint over real HTTP on `127.0.0.1`, with a fake `App` for the window (`crates/yap-core/tests/endpoint.rs`).
  - **Seam C**: the CLI contract, the real `yap` binary against the endpoint on a test port (`YAP_PORT`), in `crates/yap/tests`.
  - The page's JavaScript has no tests yet.
- **Every test file opens with a `//!` line naming its seam** and what it covers.
- **Name a test after the behaviour it pins**, as a sentence.
- **One behaviour per test, laid out as arrange, act, assert.**
- **Use real things where they're cheap** (real PTYs, temp dirs, `127.0.0.1`). Fake only the boundaries.
- **Don't sleep to synchronise.** Wait on a condition with a timeout.
- **A bug fix starts with a failing test** at the seam where the bug shows.

## Commits

- **Write commit titles as [Conventional Commits](https://www.conventionalcommits.org/)**: `feat: run the shell in a PTY`.
- **Squash-merge pull requests** with a conventional title.

## Enforced by tooling

CI (`.github/workflows/ci.yml`) runs these on macOS (`macos-15`, with fish 4) and on Linux (`ubuntu-24.04`, with WebKitGTK's headers, zsh, bash, fish and git), both with Node from `.nvmrc`, and any warning fails the build:

- `cargo fmt --all --check`, with `rustfmt.toml` (`max_width = 120`).
- `cargo clippy --workspace --all-targets --locked -- -D warnings`, with the lints in `[workspace.lints]` in `Cargo.toml`.
- `clippy::unwrap_used` in the production crates (`yap-core`, `yap`), set at each crate root.
- `cargo test --workspace --locked`, which runs the example Plugins' Backend with `node`.
- `npm run check:plugins`, which type-checks the example Plugins in `docs/plugins/examples` against `docs/plugins/yap.d.ts`.

Run all of them before you push.
