# `plugin.json`

Every Plugin's folder holds a `plugin.json`, next to its `index.html` and `plugin.js`. yap reads it when you install the Plugin and each time it opens one of its Cards. A Plugin whose `plugin.json` is wrong can't be installed, and `yap plugin list` says why.

```json
{
  "name": "scripts",
  "interface": 1,
  "backend": ["node", "backend.mjs"],
  "promptBar": false,
  "actions": [],
  "settings": {}
}
```

| Field | Type | Required | What it is |
|---|---|---|---|
| `name` | string | yes | The Plugin's name, and its folder's in yap's own folder. Use lower-case letters, digits, `-` and `_`, start with a letter or digit, and keep it to 64 characters. It can't be only digits, because those name a Card (`yap plugin send 42`). It can't be a Built-in Plugin's name (`docker`, `history`, `issues`), or a top-level key of the settings or Workspace file (`font`, `zoom`, `defaultAgent`, `theme`, `checkForUpdates`, `folders`, `environment`, `ignore`). |
| `interface` | number | yes | The version of [the interface](frontend.md) the Plugin is written for. yap offers `1` and refuses any other number. |
| `backend` | array of strings | no | The program its [Backend](backend.md) runs, then its arguments. A program named by a path (`./backend.sh`) is in the Plugin's folder. A program named by a word (`node`) is looked up on `PATH`, and `yap` is yap's own binary. An empty array, or an empty program, is refused. |
| `promptBar` | boolean | no | `true` puts yap's prompt bar under the Card ([References](frontend.md#references)). Defaults to `false`. |
| `actions` | array | no | Buttons the Plugin adds to other kinds of Card, 8 at most ([Actions](#actions)). |
| `settings` | object | no | What you can set for the Plugin, by key ([Settings](#settings)). |

yap ignores other fields at the top level.

## The interface version

`interface` lets a Plugin and yap tell whether they fit. A new version of yap that changed the interface in a way that breaks Plugins would offer a new number. A Plugin written for a number this yap doesn't offer is refused at install, and an installed one is listed as one that can't be opened, with the reason.

## Actions

An Action is a button a Plugin adds to the top bar of another kind of Card. It opens the Plugin's Card on what that Card shows ([ADR 0017](../adr/0017-plugins-add-actions-to-other-cards.md)). An Action is data in `plugin.json` because the Plugin runs no code until its Card opens. yap draws the button with its own icons.

The History, a Built-in Plugin, adds this one to every Viewer of a file in git:

```json
"actions": [{
  "on": "viewer",
  "when": ["git"],
  "icon": "history",
  "title": "The History of {name}{badges}",
  "input": { "root": "{root}", "path": "{path}" },
  "reuse": true
}]
```

| Field | Type | Required | What it is |
|---|---|---|---|
| `on` | string | yes | The kind of Card the button goes on. Only `viewer` exists. |
| `when` | array of strings | no | What must hold of the Card for the button to show. Only `git` exists: the Card's file is in git. |
| `icon` | string | yes | One of yap's icons, by name: `history`, `terminal`, `settings`, `search` or `plugin`. A name yap doesn't know shows as `plugin`. A name holds only lower-case letters and `-`, up to 32 characters. |
| `title` | string | yes | The button's tooltip, up to 200 characters. |
| `input` | any JSON | no | The input the Plugin's Card is opened with. Defaults to `null`. |
| `reuse` | boolean | no | `true` gives the input to the Plugin's Card that's open in the window, if there is one, rather than opening another Card. With a Backend, the Backend reads `{"from":"action","message":<input>}`. Without one, yap calls the Frontend's `open(input)` again. |

Other fields in an Action are refused.

### Slots

In `title`, and in every string anywhere in `input`, yap fills in the **slots** of the Card the button is on. A slot is a lower-case word in braces. A Viewer has these:

| Slot | What it is |
|---|---|
| `{root}` | The root of the Place the Viewer's file is in |
| `{path}` | The file's path, relative to `{root}` |
| `{name}` | The file's name |
| `{badges}` | The file's Badges, as ` [c] [fix-login]`, or nothing |

A slot the kind of Card doesn't have, a `when` or `on` yap doesn't know, an `icon` that isn't a name, or more than 8 Actions make a Plugin one that can't be opened.

Actions show only on Cards' top bars, not in the Search or ⌘P. On a narrow Card, two or more Actions fold into one button that fans them out, as the split button does.

## Settings

A setting is something you choose once and keep in every Workspace. yap stores it, checks it and draws its control in the Settings Card, beside yap's own Settings; the Plugin only reads it ([ADR 0020](../adr/0020-plugins-have-settings-beside-yaps-own.md)).

```json
"settings": {
  "forges": {
    "type": { "map": { "enum": ["github", "gitlab"] } },
    "default": {},
    "title": "Forges",
    "description": "Whether a host is GitHub or GitLab, when gh and glab don't say."
  }
}
```

The key is the setting's name, of letters, digits, `-` and `_`.

| Field | Required | What it is |
|---|---|---|
| `type` | yes | `"boolean"`, `"number"`, `"string"`, `{ "enum": ["a", "b"] }` (one of these strings), or `{ "map": <one of those> }`: a map from any string to values of that type. |
| `default` | yes | The value while no file sets one. It must be of the type. |
| `title` | yes | What the Settings Card calls it. |
| `description` | yes | What the Settings Card says it does. `code` in backticks shows as code. |
| `scope` | no | `"you"`: only your settings file can set it, not a Workspace file. |

A type yap doesn't know, a default that doesn't fit its type, an enum with no values or another field makes the Plugin one that can't be opened.

Settings are stored at the top level of your [settings file](../settings.md) under the Plugin's name, as `"issues": { "forges": { "git.acme.dev": "gitlab" } }`. A [Workspace file](../workspace-file.md) overrides them setting by setting (under `yap.issues` in a `.code-workspace`), and a map is one setting, so it replaces yours whole. A value that doesn't fit its type is ignored, and the Settings Card says what's wrong.

A [Backend](backend.md#the-settings-line) and a [Frontend](frontend.md#settingsvalues) hear the values as they apply. [`examples/scripts`](examples/scripts) declares one.

A later yap can add a Setting whose key is an installed Plugin's name. yap's wins: the Plugin hears its defaults, the Settings Card leaves its settings out, and both the Settings Card and `yap plugin list` say so.
