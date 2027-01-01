# Workspace files

A Workspace file lists the Folders of a Workspace and holds its settings. You don't need one to open a single folder.

```sh
yap save app.yap-workspace    # save the Workspace yap has open
yap app.yap-workspace         # open it
```

`yap save` needs `--force` to write over an existing file.

The File menu does the same from the window (on Linux, in the window's own menu bar):

- **Save Workspace As…** (⇧⌘S) saves the window's Workspace as a Workspace file, starting in the Workspace root with `<root folder>.yap-workspace`. The dialog asks before saving over a file. The window then belongs to the new file.
- **Add Folder to Workspace…** adds a folder to the Workspace file's `folders`, and the window shows it at once. A Workspace without a file is saved as one first. Like the Settings Card, it drops the file's comments.
- **Open…** (⌘O) opens a folder, or on macOS a Workspace file, in a window of its own. **Open File…** (⇧⌘O) opens a Workspace file as a Workspace, and any other file as a Viewer in the window.

## Formats

yap reads and writes two formats. The file's extension says which.

`.yap-workspace` is yap's own:

```jsonc
{
  "folders": [{ "path": "web", "name": "Deployment" }, { "path": "web/frontend" }],
  "environment": {
    "variables": { "LOG_LEVEL": "debug" },
    "file": "secrets/dev.env"
  },
  "ignore": ["vendor/", "*.lock"],
  "defaultAgent": "codex"
}
```

`.code-workspace` is Cursor's and VS Code's. yap's settings go in its `settings` block, after `yap.`:

```jsonc
{
  "folders": [{ "path": "web" }],
  "settings": {
    "editor.tabSize": 2,
    "yap.environment": { "variables": { "LOG_LEVEL": "debug" } },
    "yap.ignore": ["vendor/"],
    "yap.defaultAgent": "codex"
  }
}
```

Both are JSON, with comments and trailing commas allowed. yap ignores keys it doesn't know. Paths are relative to the Workspace file, which can be anywhere.

Saving over a `.code-workspace` keeps Cursor's own settings and tasks, but not comments. Saving a `.code-workspace` as a `.yap-workspace` leaves them behind; the original isn't touched.

## Settings

Only `folders` is required.

| Key | What it sets |
|---|---|
| `folders` | The Workspace's Folders. The first is the Workspace root, where new Terminals start. `name` is the Folder's Badge, instead of its name on disk. |
| `environment` | The environment variables of new Terminals: see [below](#environment). |
| `ignore` | Files to hide from ⌘P, the Search and Find in the Workspace: patterns as in `.gitignore`, matched inside each Folder, its submodules and its Worktrees. A hidden file still opens from a link, the History or `yap open`. |
| `font`, `zoom`, `defaultAgent`, `theme` | Override your [Settings](settings.md), key by key. |
| A [Plugin's name](plugins/manifest.md#settings) | Overrides that Plugin's settings, setting by setting. |
| `checkForUpdates` | Can't be set here: updates are for the whole app, so only your [Settings](../README.md#updating) set it, and a Workspace file that sets it is ignored. |

## Environment

The variables come from two places:

- **`environment.variables`**, in the Workspace file itself.
- **The env file.** That's the one `environment.file` names. Without it, yap loads the env file named after the Workspace file, next to it, if there is one: `sb.wat.env` for `sb.wat.yap-workspace` or `sb.wat.code-workspace`. Keep it out of git: it may hold secrets.

The env file is plain dotenv:

```sh
# a comment
API_URL=http://localhost:8000
export TOKEN='taken as it is, $ and all'
GREETING="hello\nthere"
```

Values aren't expanded: `$HOME` stays `$HOME`.

yap reads the env file each time a Terminal opens. Terminals that are open already keep the variables they started with until you run **Reload the Workspace's environment** from ⇧⌘P: the shell in each Terminal then loads the variables again at its prompt, unsets those gone from the file, and leaves alone the ones yap didn't set: a reload sets them over what your dotfiles set. A Terminal running a Program, such as an Agent, reloads at its next prompt; the Program keeps what it started with. yap never reloads by itself when the file changes ([ADR 0019](adr/0019-commands-run-from-p.md)). If the file can't be read or has a bad line, the Terminal still opens, and yap says what's wrong.

When several set the same variable, the later one in this list wins:

1. the environment yap was started with
2. the env file
3. `environment.variables`
4. yap's own variables, such as `YAP_TERMINAL`
5. your shell's dotfiles, such as `.zshrc`

yap adds its plugin to `CLAUDE_CODE_PLUGIN_DIRS`, after what you set.

## Edits

Edits to the Workspace file apply at once, except that open Terminals keep their environment, until you reload it, and their folder. If an edit breaks the file, yap keeps the last good version and says so.

A Folder that doesn't exist is left out, and joins once it appears. If the root doesn't exist, the Workspace doesn't open.
