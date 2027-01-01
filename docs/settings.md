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
| `checkForUpdates` | `true` | Whether yap looks for a newer release at launch and then daily: see [Updating](../README.md#updating). `false` turns the check off. |

It's JSON, with comments and trailing commas allowed. yap ignores keys it doesn't know. It also ignores a bad value, and says so in the window. If the whole file isn't valid JSON, yap keeps the Settings it had.

## Plugins' settings

A Plugin can declare [settings of its own](plugins/manifest.md#settings). They're in the same files, at the top level under the Plugin's name, and in the same Settings Card:

```jsonc
{
  "theme": "Aura Dark",
  "scripts": { "runner": "pnpm" }
}
```

A Workspace file overrides them as it does yap's own, except those a Plugin keeps for your settings file. A setting whose Plugin isn't installed isn't shown, and its key stays in the file. A Built-in Plugin's settings are documented here; other Plugins document theirs.

### `issues.forges`

Which Forge a host is, `github` or `gitlab`, for the [issues Plugin](plugins.md#built-in-plugins):

```jsonc
{ "issues": { "forges": { "git.acme.dev": "gitlab" } } }
```

You rarely need it: `github.com` and `gitlab.com` are known, and any other host is the Forge whose CLI (`gh` or `glab`) is signed in to it. A host it names is that Forge whatever the CLIs say. Its default is `{}`.

## Overriding in a Workspace

A [Workspace file](workspace-file.md) can override any of yap's Settings but `checkForUpdates`, key by key: one that sets only `font.size` keeps your `font.family`. Updates are for the whole app, so only your Settings file sets `checkForUpdates`; a Workspace file that sets it is ignored.

## The Settings Card

The Card has two scopes. **You** changes your settings file; under it, a Setting the Workspace file overrides says so. **This Workspace** changes the window's [Workspace file](workspace-file.md), under `yap.` in a `.code-workspace` and plainly in a `.yap-workspace`; it shows only when the window has one (a single folder has none, and `yap save` or File › Save Workspace As… makes one). `checkForUpdates` is under You only. A filter field at the top narrows the list, and a bad value in a file shows next to its key.

When you change a Setting, yap rewrites the file as JSON, keeping the order of its keys. **The Card drops comments** (yap still reads a file that has them), as `yap save` does for a `.code-workspace`. A Setting set back to its default removes its key under You, so the file only holds what differs. **Reset all settings** asks first, then leaves your file as `{}`; in a Workspace file it removes only the Settings. While a file isn't valid JSON the Card doesn't write it: it says so, and the edit link opens the file for you to fix.

A debug build of yap reads `yap-dev/settings.json` in the same folder instead. `YAP_SETTINGS` points any build at another file.
