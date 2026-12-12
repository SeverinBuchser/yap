# Commands

The `yap` binary installs, lists and opens Plugins. Agents run the same commands, so a Plugin is something an Agent can open and wait on. `yap help` lists every command.

| Command | What it does |
|---|---|
| [`yap plugin install <folder> [--yes]`](#yap-plugin-install) | Installs or updates a Plugin |
| [`yap plugin uninstall <name>`](#yap-plugin-uninstall) | Removes it |
| [`yap plugin list`](#yap-plugin-list) | Lists the Plugins yap can open |
| [`yap plugin open <name> [<file> \| --input <json>] [--wait [--message <text>] [--messages]]`](#yap-plugin-open) | Opens its Card, and waits on it |
| [`yap plugin send <name or Card id> <message>`](#yap-plugin-send) | Sends open Cards a message |

## `yap plugin install`

```sh
yap plugin install ./scripts
yap plugin install ./scripts --yes
```

Copies the Plugin in `<folder>` into yap's own folder, or updates the installed Plugin of that name. It needs no running yap. It refuses:

- a folder without a valid `plugin.json`, `index.html` and `plugin.js`, and says what's missing or wrong;
- a Plugin written for an interface this yap doesn't offer, and leaves what was installed in place;
- a Built-in Plugin's name.

It prints `installed the Plugin <name>`, or `updated the Plugin <name>`. The name is the one in `plugin.json`, not the folder's. Before installing a Backend, it shows the Backend's command and asks. It asks again when an update changes the command. `--yes` installs without asking, for scripts.

## `yap plugin uninstall`

```sh
yap plugin uninstall scripts
```

Removes the installed Plugin. A Built-in Plugin can't be removed.

## `yap plugin list`

Shows the Plugins yap can open, one per line: Built-in Plugins, marked as such, and installed ones, with each Backend's command. A Plugin that can't be opened is listed with the reason, such as a damaged `plugin.json` or an interface this yap no longer offers.

```
$ yap plugin list
docker  (built in; Backend: yap backend docker)
history  (built in; Backend: yap backend history)
pick
scripts  (Backend: node backend.mjs)
old  (can't be opened: the Plugin old is written for interface 2, and this yap offers interface 1: update the Plugin or yap)
```

## `yap plugin open`

```sh
yap plugin open pick --input '{"question":"Which?","options":["a","b"]}'
yap plugin open pick question.json --wait
yap plugin open pick question.json --wait --message 'Pick one to go on'
yap plugin open scripts --wait --messages
```

Opens the Plugin's Card at its Home: a tab beside the Card you used last that isn't a Terminal, never over the Terminal the command runs in ([ADR 0018](../adr/0018-new-cards-open-in-a-home.md)). It takes Focus only with `--wait`. Its input is the JSON in `<file>`, or the JSON given with `--input`, or `null` without either. In a yap Terminal, the Card opens in that Terminal's window. Without `--wait`, the command returns once the Card is open.

### `--wait`

Holds until the Card ends, then prints how it ended and exits 0:

| The Card ended with | The command prints |
|---|---|
| The Plugin's response | The response, as one line of JSON |
| You closed it, or the Plugin called `yap.close()` | `Closed: …` |
| A Reply in its reply bar (a Plugin with `"promptBar": true`) | `{"kind":"done"}` or `{"kind":"reply","text":…,"references":[…]}`. The Card stays open |

While it waits, the Agent that ran it shows as blocked, with `--message` as what it waits for. A Card with a prompt bar shows `--message` in its reply bar. If the command ends first, for example when you press Ctrl+C, the Card closes. If yap quits, the command exits 1.

### `--messages`

With `--wait`, also passes messages both ways as JSON lines:

- Each line of stdin that is JSON goes to the Plugin as a message: to the Frontend's `receive`, or to the Backend as `{"from":"command"}`. Blank lines are skipped, and a line that isn't JSON is reported on stderr.
- What the Plugin sends to the command comes out as `{"message":…}` lines: the Frontend's `yap.send`, or the Backend's `{"to":"command"}`.
- The end comes out as `{"response":…}`, or `{"reply":…}`, or `Closed: …`.

```sh
$ echo '{"filter":"post"}' | yap plugin open pick question.json --wait --messages
{"response":{"picked":"Postgres","why":""}}
```

## `yap plugin send`

```sh
yap plugin send scripts refresh
yap plugin send history '{"show":{"path":"src/auth.rs"}}'
yap plugin send 42 '{"filter":"post"}'
```

Sends a message to every Card of the Plugin open in the window, or to the one Card with that id. A name made only of digits is a Card's id. The message is parsed as JSON, and anything that isn't JSON is sent as a string, so `refresh` sends `"refresh"`. Each Card's Backend reads it as `{"from":"command"}`, or without a Backend the Frontend's `receive` gets it. The command only delivers and prints nothing. It fails when no such Card is open.
