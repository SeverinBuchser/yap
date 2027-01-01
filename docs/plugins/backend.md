# The Backend

A Backend is a program yap runs beside each Card of its Plugin ([ADR 0013](../adr/0013-a-plugin-can-bring-a-backend.md)). It does what the sandboxed Frontend can't: read files, run programs, ask a server, keep state. A Plugin names its Backend in [`plugin.json`](manifest.md):

```json
{ "name": "scripts", "interface": 1, "backend": ["node", "backend.mjs"] }
```

Each Card gets a Backend of its own: two Cards of the same Plugin run the program twice.

## The protocol

A Backend talks to yap in **JSON lines**: one JSON object per line, ending in `\n`, on stdin and stdout. Write nothing else on stdout. Use stderr for logs.

With a Backend, the Frontend talks only to it. The Frontend's `send` and `respond` go to the Backend, and the Frontend's `receive` hears only the Backend. Commands such as `yap plugin send` reach the Backend too.

### What it reads

Each line is `{"from": <where>, "message": <JSON>}`:

| `from` | When | `message` |
|---|---|---|
| `input` | First, always | The input the Card was opened with: `--input`, an Action's input, or `null` from the Search |
| `waiting` | Right after `input`, and again when the command stops waiting | `true` while a command waits on the Card (`--wait`), `false` when none does |
| `workspace` | Next, and again whenever it changes | [The Workspace](#the-workspace-line) of the Card's window |
| `settings` | After `workspace`, and again whenever a value changes. Only for a Plugin that declares settings | [The settings](#the-settings-line) |
| `card` | The Frontend called `yap.send(message)` | `message` |
| `respond` | The Frontend called `yap.respond(response)`. The Card closes, and `closed` follows | `response` |
| `command` | A JSON line on the stdin of `yap plugin open … --wait --messages`, or `yap plugin send` | The message |
| `action` | An Action with `"reuse": true` gave the open Card its input | The Action's input |
| `terminal` | [A Terminal you asked to hear of](#hearing-when-the-command-ends) ran its command, or closed first | `{"id": …, "ended": true}` or `{"id": …, "closed": true}` |
| `closed` | Last: the Card is closing. This line has no `message` | none |

### What it writes

Each line is `{"to": <where>, "message": <JSON>}`:

| `to` | What happens |
|---|---|
| `card` | The Frontend's `receive(message)` gets `message`. |
| `command` | The command waiting on the Card with `--messages` prints `{"message":…}`. A command waiting without `--messages` prints nothing for it. With no command waiting, it's dropped. |
| `respond` | The final response. The waiting command prints it, and the Card closes. |
| `terminal` | `message` is a command line, as a string or as `{"run": …, "id": …}` to [hear when it ends](#hearing-when-the-command-ends). A new Terminal in the Card's window runs it in your login shell ([ADR 0015](../adr/0015-a-backend-can-open-a-terminal.md)). Quote what you put in it. A blank command line, or one from a Card that is closing, opens nothing. |

yap logs a line it can't read to its own stderr, and the Backend carries on.

### Hearing when the command ends

Give the `terminal` line an `id` you choose, and yap tells you once when its command ends ([ADR 0021](../adr/0021-a-backend-hears-when-its-terminal-ends.md)):

```
write:  {"to":"terminal","message":{"run":"gh auth login --hostname github.com","id":"login"}}
read:   {"from":"terminal","message":{"id":"login","ended":true}}
```

- `{"id":"login","ended":true}`: the Terminal's shell showed its prompt again after the command started. The command may have failed, as there is no exit code: check for yourself what you need, such as with `gh auth status`.
- `{"id":"login","closed":true}`: the Terminal closed before the command ended.

**Don't depend on hearing.** Nothing comes for a Terminal without shell integration (a shell that isn't zsh, bash or fish, macOS's own `/bin/bash`, or with the integration turned off), and a Card that comes back with the Layout doesn't hear of Terminals opened before. Keep a way for your Card to go on by hand, such as an Ask again button.

It comes only to the Backend that opened the Terminal, only while its Card is open. A `terminal` line that is a plain string hears nothing.

### The `waiting` line

```json
{"from":"waiting","message":true}
```

`true` when a command waits on the Card, and `false` when none does, as for a Card opened from the Search or restored with the Layout. It comes as `false` again when the command stops waiting: a Reply answered it, or the command went away, which closes the Card. So offer to answer only while it's `true`.

### The `workspace` line

```json
{
  "root": "/Users/you/src/app",
  "places": [
    { "root": "/Users/you/src/app", "name": "app", "badges": [], "git": true, "worktree": false },
    { "root": "/Users/you/src/app/.worktrees/fix-login", "name": "fix-login", "badges": ["fix-login"], "git": true, "worktree": true }
  ]
}
```

`root` is the Workspace root. Each Place has its root, its name, its Badges, whether it's in git, and whether it's a Worktree. A Place's `root` is what [`yap.openFile`](frontend.md#yapopenfile-root-path-) and [`yap.reference`](frontend.md#references) take. yap sends the line once before anything from the Card, and again only when the Workspace changes.

### The `settings` line

Every [setting](manifest.md#settings) the Plugin declares, by its key, as it applies in the Card's window: the Workspace file over your settings file over the default.

```json
{"from":"settings","message":{"forges":{"git.acme.dev":"gitlab"}}}
```

## Its life

1. **Start.** yap starts the Backend once the Card's page has loaded, in the Plugin's installed folder, with your rights and yap's environment. A program named by a path (`./backend.sh`) is in that folder. A program named by a word (`node`) is looked up on `PATH`. `yap` is yap's own binary. An app started from the Dock or a launcher gets a short `PATH`, so yap adds `/opt/homebrew/bin`, `/usr/local/bin`, `~/.docker/bin` and `/Applications/Docker.app/Contents/Resources/bin`. A program found only through your shell's startup files, such as an `nvm` Node, isn't found: name it by its full path, or install it where yap looks.
2. **Run.** It reads `input`, then `waiting`, then `workspace`, then `settings` if the Plugin declares any, then the rest as they happen. What reached the Card before the Backend started waits for it.
3. **End by itself.** Exiting with 0 closes the Card. Failing, with another exit code or a signal, leaves the Card open, showing how it ended, the last 4000 bytes of its stderr, and a Close button. A Backend that can't start fails the same way.
4. **Be stopped.** When the Card closes, the Backend reads `{"from":"closed"}`, then its stdin ends. Exit then. One that hasn't exited a second later gets SIGTERM, and a second after that is killed. What it writes until then still reaches the waiting command, so a Backend can write a last `respond`. When yap quits, it gets SIGTERM at once.

A Card of a Plugin with a Backend is saved with the Layout. When yap starts again, the Card comes back, and a new Backend reads the same `input`.

## Answering the command

A command that waited with `--wait` prints the response the Card ends with, and only the Backend can give it. Either the Backend responds by itself (`{"to":"respond","message":…}`), or it passes on the Frontend's: when the Frontend calls `yap.respond(response)`, the Backend reads `{"from":"respond","message":…}`, then `closed`. It must write a `respond` before it exits, or the command prints `Closed: …`. Pass the response on as it is, or add what only the Backend knows:

```js
if (from === "respond") say("respond", message);
```

## Examples

### Node

A minimal Backend that greets its Card and echoes what the Frontend sends. [`examples/scripts/backend.mjs`](examples/scripts/backend.mjs) is a whole one, with the same loop:

```js
import { createInterface } from "node:readline";

const say = (to, message) => process.stdout.write(JSON.stringify({ to, message }) + "\n");

for await (const line of createInterface({ input: process.stdin })) {
  const { from, message } = JSON.parse(line);
  if (from === "input") say("card", { hello: message });
  else if (from === "card") say("card", { echo: message });
  else if (from === "respond") say("respond", message); // pass the Frontend's answer on
  else if (from === "closed") break;
}
```

### In other languages

Python:

```python
#!/usr/bin/env python3
import json, sys

def say(to, message):
    print(json.dumps({"to": to, "message": message}), flush=True)

for line in sys.stdin:
    event = json.loads(line)
    if event["from"] == "input":
        say("card", {"hello": event["message"]})
    elif event["from"] == "card":
        say("card", {"echo": event["message"]})
    elif event["from"] == "respond":
        say("respond", event["message"])
    elif event["from"] == "closed":
        break
```

Flush after each line (`flush=True`), or yap won't see it until the buffer fills.

A shell script, for Backends that only run commands. It can't parse JSON, so it matches the lines it expects:

```sh
#!/bin/sh
say() { printf '{"to":"%s","message":%s}\n' "$1" "$2"; }
while IFS= read -r line; do
  case "$line" in
    *'"from":"card","message":"refresh"'*) say card "$(uptime | jq -Rs .)" ;;
    *'"from":"closed"'*) exit 0 ;;
  esac
done
```

Make a script executable (`chmod +x backend.sh`) and name it by its path, as `"backend": ["./backend.sh"]`. Installing keeps its permissions.

## Testing a Backend

A Backend is a program that reads lines, so test it without yap. Feed it what yap would send, and read what it writes:

```sh
printf '%s\n' \
  '{"from":"input","message":null}' \
  '{"from":"waiting","message":false}' \
  '{"from":"workspace","message":{"root":"/tmp/app","places":[{"root":"/tmp/app","name":"app","badges":[],"git":false,"worktree":false}]}}' \
  '{"from":"card","message":"refresh"}' \
  '{"from":"closed"}' | node backend.mjs
```

yap's own tests also run [`examples/scripts`](examples/scripts) through yap, in `crates/yap-core/tests/examples.rs`.
