# Settings

yap's Settings are in `~/.config/yap/settings.json`. ⌘, opens it in your text editor, and creates it if there's none yet. Edits apply at once.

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
| `zoom` | `100` | The window's zoom, in percent, from 50 to 200. ⌘+ and ⌘− change it for one window, and ⌘0 goes back to this. |
| `defaultAgent` | `"claude"` | The Agent a Prompt starts: a command name, without flags |

It's JSON, with comments and trailing commas allowed. yap ignores keys it doesn't know. It also ignores a bad value, and says so in the window. If the whole file isn't valid JSON, yap keeps the Settings it had.

A [Workspace file](workspace-file.md) can override any of them, key by key: one that sets only `font.size` keeps your `font.family`.

A debug build of yap reads `~/.config/yap-dev/settings.json` instead. `YAP_SETTINGS` points any build at another file.
