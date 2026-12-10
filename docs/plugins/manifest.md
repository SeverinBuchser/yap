# `plugin.json`

Every Plugin's folder holds a `plugin.json`, next to its `index.html` and `plugin.js`. yap reads it when you install the Plugin and each time it opens one of its Cards. A Plugin whose `plugin.json` is wrong can't be installed, and `yap plugin list` says why.

```json
{
  "name": "scripts",
  "interface": 1,
  "backend": ["node", "backend.mjs"],
  "promptBar": false,
  "actions": []
}
```

| Field | Type | Required | What it is |
|---|---|---|---|
| `name` | string | yes | The Plugin's name, and its folder's in yap's own folder. Use lower-case letters, digits, `-` and `_`, start with a letter or digit, and keep it to 64 characters. It can't be only digits, because those name a Card (`yap plugin send 42`). It can't be a Built-in Plugin's name (`docker`, `history`). |
| `interface` | number | yes | The version of [the interface](frontend.md) the Plugin is written for. yap offers `1` and refuses any other number. |
| `backend` | array of strings | no | The program its [Backend](backend.md) runs, then its arguments. A program named by a path (`./backend.sh`) is in the Plugin's folder. A program named by a word (`node`) is looked up on `PATH`, and `yap` is yap's own binary. An empty array, or an empty program, is refused. |
| `promptBar` | boolean | no | `true` puts yap's prompt bar under the Card ([References](frontend.md#references)). Defaults to `false`. |
| `actions` | array | no | Buttons the Plugin adds to other kinds of Card, 8 at most ([Actions](#actions)). |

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
