# yap updates itself, as wat does

yap replaces its own install with a newer GitHub release, after checking the release's `SHA256SUMS`, as wat does (wat's ADR 0004). It installs where you can always write without sudo (#16): on macOS `~/Applications/yap.app`, with a `~/.local/bin/yap` link to its binary, and on Linux (#18) `~/.local/bin/yap`, which an update replaces by a rename, together with the launcher entry and icons in the XDG data home. Only the app checks for a release, at launch and daily, unless the Setting `checkForUpdates` is `false`. Agents' commands never check: they'd add latency and noise to output an Agent reads and can't act on. yap has no menu bar icon, so it offers an update in its app menu (macOS only: Linux has no menu bar) and in a notice in the window. Restarting ends every Terminal's Session, so yap asks before it restarts while a Terminal runs a Program or a working Agent.

## Considered Options

- **Tauri's updater plugin**: signed updates, but a signing key to keep for as long as yap is released. Losing it strands every install.
- **A crate shared with wat**: one copy of the update code, but a third repository to release whenever either app needs a change. The code is copied instead.
- **Only a check, with "run install.sh again" as the remedy**: less code, but you'd do by hand what the app can do.

## Consequences

- `SHA256SUMS` catches a broken download, not a release replaced by someone who controls the repository: both come from the same place.
- `checkForUpdates` is the only Setting a Workspace file can't override, since updates are for the whole app.
- Debug builds never check or install: they don't run from an install.
- On macOS the restart has LaunchServices open the bundle only once the old process has exited, as Sparkle does. Opening it while the old one runs (`open -n`, Tauri's restart) starts a second instance with its own Dock icon, and the icon pinned to the Dock no longer opens yap.
- After a restart, Claude Code's Conversations resume (#11), but other Programs end, and an Agent waiting with `--wait` gets exit 1.
