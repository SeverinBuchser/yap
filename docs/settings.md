# Settings

yap's Settings are in `~/.config/yap/settings.json` (`$XDG_CONFIG_HOME/yap/settings.json` on Linux, when that variable names an absolute path). ⌘, (Ctrl+Shift+, on Linux) opens the Settings Card, where each Setting has a control, a description and a button to reset it. Changes apply at once, with no Save button. The Card's **Edit settings.json** link opens the file in your text editor instead, and creates it if there's none yet: the default app for `text/plain` on Linux, falling back to `xdg-open`, which often picks a browser for a `.json` file. Edits apply at once.

```jsonc
{
  "font": { "size": 14 },
  "defaultAgent": "codex"
}
```

The file only needs what you want to change:

| Key | Default | What it sets |
|---|---|---|
| `font.family` | `"Menlo"` | The font of Terminals and all other monospaced text. If it isn't installed, yap uses Menlo. |
| `font.size` | `13` | The font size of Terminals only |
| `zoom` | `100` | The window's zoom, in percent, from 50 to 200. ⌘+ and ⌘− (Ctrl+Shift+ the same on Linux) change it for one window, and ⌘0 goes back to this. |
| `defaultAgent` | `"claude"` | The Agent a Prompt starts: a command name, without flags |
| `theme` | `"Aura Dark"` | The Theme: a name, or `{ "mode": "system", "light": "Aura Light", "dark": "Aura Dark" }` to follow the system's light or dark mode. See [Themes](themes.md), which also says how to write your own. |
| `checkForUpdates` | `true` | Whether yap looks for a newer release at launch and then daily: see [Updates](#updates). `false` turns the check off. |

It's JSON, with comments and trailing commas allowed. yap ignores keys it doesn't know. It also ignores a bad value, and says so in the window. If the whole file isn't valid JSON, yap keeps the Settings it had.

A [Workspace file](workspace-file.md) can override any of them but `checkForUpdates`, key by key: one that sets only `font.size` keeps your `font.family`. Updates are for the whole app, so only your Settings file sets `checkForUpdates`; a Workspace file that sets it is ignored.

## The Settings Card

The Card has two scopes. **You** changes your settings file; under it, a Setting the Workspace file overrides says so. **This Workspace** changes the window's [Workspace file](workspace-file.md), under `yap.` in a `.code-workspace` and plainly in a `.yap-workspace`; it shows only when the window has one (a single folder has none, and `yap save` makes one). `checkForUpdates` is under You only. A filter field at the top narrows the list, and a bad value in a file shows next to its key.

When you change a Setting, yap rewrites the file as JSON, keeping the order of its keys. **The Card drops comments** (yap still reads a file that has them), as `yap save` does for a `.code-workspace`. A Setting set back to its default removes its key under You, so the file only holds what differs. **Reset all settings** asks first, then leaves your file as `{}`; in a Workspace file it removes only the Settings. While a file isn't valid JSON the Card doesn't write it: it says so, and the edit link opens the file for you to fix.

A debug build of yap reads `yap-dev/settings.json` in the same folder instead. `YAP_SETTINGS` points any build at another file.

## Updates

yap updates itself. At launch, and then daily, the app looks for a newer release on GitHub: a stable install is offered stable releases only, a pre-release install the newest of either kind. Only the app checks. The commands Agents run never do.

When it finds one, yap shows a notice at the foot of the window with an Install button, and sends one system notification per version. The yap menu on macOS offers the same: **Check for Updates…**, then **Install yap X.Y.Z**, then **Restart to Run yap X.Y.Z**.

Installing checks the download against the release's `SHA256SUMS`, then replaces the install the running binary belongs to: on Linux the binary, with its launcher entry and icons in your data home; on macOS the `yap.app` bundle. Linux has no menu bar, so the notice is where an update is offered there. An install yap can't write to is refused, and the message points to `install.sh`. `yap update` does the same from a shell, then tells a running app, whose menu offers the restart.

Restarting happens only when you choose it. If a Terminal runs a Program or a working Agent, yap asks first, and names them: "Terminal 2 (claude, working) and Terminal 3 (npm run dev) will stop." Otherwise it restarts at once. After a restart, Claude Code's Conversations resume; other Programs end, and an Agent waiting with `--wait` gets exit 1.

A debug build never checks or installs: its menu has no update items, and `yap update` says it's a dev build.
