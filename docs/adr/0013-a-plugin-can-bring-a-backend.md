# A Plugin can bring a Backend

ADR 0009 keeps a Plugin in a sandbox: it can't start programs, read files or use the network, and what it shows comes from the command that opened its Card. So a Plugin that shows something live, such as Docker's containers, needs a script someone keeps running. Its Card closes when that script ends, can't be opened from the Search, and doesn't come back when yap starts again (#31).

A Plugin is now a **Frontend**, the web code of ADR 0009, and maybe a **Backend**: a program yap runs for each of its Cards, named in `plugin.json`.

```json
{ "name": "docker", "interface": 1, "backend": ["./backend.sh"] }
```

The interface stays version 1. Backward compatibility with yaps that predate Backends isn't needed.

### Lifetime

yap starts the Backend once the Card's Frontend has loaded, in the Plugin's folder, so nothing it writes is lost before the page can show it. When the Card closes, yap writes `closed` and ends the Backend's stdin; one that hasn't exited a second later gets SIGTERM, and a second after that it's killed. That second lets a Backend answer the waiting command as it stops. When the Backend exits with 0, the Card closes. When it fails, or can't start, the Card stays open with the end of its stderr and a Close button. When yap quits, every Backend gets SIGTERM at once.

A program named by a path (`./backend.sh`) is in the Plugin's folder; one named by a word is looked up on `PATH`, to which yap adds `/opt/homebrew/bin` and `/usr/local/bin`, since an app started from the Finder gets a `PATH` without them. The program `yap` is yap's own binary (ADR 0014).

### Messages

The Backend sits between the Frontend and the command line. The Frontend talks only to its Backend: its `send` and `respond` go to the Backend, and its `receive` hears only the Backend. The Backend talks to the Frontend and to the command line. They exchange JSON lines over the Backend's stdin and stdout. The Backend starts once per Card, so a message is one line on a pipe, not a program run.

The Backend writes:

```
{"to":"card","message":…}      to the Frontend's receive(message)
{"to":"command","message":…}   to the command line, as often as it likes
{"to":"respond","message":…}   the final response: the waiting command prints it, and the Card closes
```

The Backend reads:

```
{"from":"input","message":…}    first: the input the Card was opened with
{"from":"card","message":…}     the Frontend's send(message)
{"from":"respond","message":…}  the Frontend's respond(response); the Card then closes
{"from":"command","message":…}  from the command line
{"from":"closed"}               last: the Card is closing
```

The command line reaches a Card in two ways:
- The command that opened it with `yap plugin open --wait --messages`: its stdin lines arrive as `command`, and the Backend's `command` lines come out as its `{"message":…}` lines.
- `yap plugin send <plugin|card id> <message>`: any command delivers a message to every open Card of that Plugin in the window, or to one Card. It only delivers. A command that wants answers opens its own Card with `--wait --messages`. A Card without a Backend gets the message in its Frontend's `receive`.

Messages are JSON because the Frontend gets them as JavaScript values, and Tauri carries values between Rust and the page as JSON anyway, so it's the format at both ends. A message on the command line that isn't JSON is sent as a string: `yap plugin send docker refresh` sends `"refresh"`.

A Card with no command behind it (opened from the Search, or restored) drops the Backend's `command` lines, and its `respond` just closes it. When the Frontend responds, the waiting command gets the Backend's response if it writes one as it stops, and `Closed` otherwise.

### No command needed

A Plugin with a Backend needs no command behind its Card. So it can be opened from the Search and ⌘P (#30). Its Cards are saved with the Layout, and come back with the input they were opened with: their Backend starts again.

### Trust

The Frontend stays in the sandbox; all of ADR 0009 holds for it. The Backend is software you install. It runs with your rights, and no list of permissions can hold a process, so yap doesn't pretend one does. `yap plugin install` shows the Backend's command and asks before installing, and again when an update changes the command; `--yes` skips the question. A Plugin with a Backend is installed with its whole folder, as its Backend may need any of it. `yap plugin list` marks Plugins with a Backend. A Plugin without one is as contained as before.

### Built-in Plugins (#32)

A Built-in Plugin's Backend is yap's own binary, run as a separate program (`yap backend <name>`), speaking the same lines. So there is one kind of Backend, built-ins test the same path as everyone else, and a crashing Backend ends only its Card. ADR 0014 says how Built-in Plugins ship.

## Considered Options

- **Keep ADR 0009, with a script outside yap feeding the Card** (a login agent): works today, but the Card closes with the script, it opens wherever yap puts it, and it can't be opened from the Search or come back with the Layout.
- **`yap.exec(...)` in the Frontend, limited to commands named in `plugin.json`**: looks narrower, but once a command like `docker` may run, its arguments can do anything. It's a permission list that doesn't hold, and it puts running programs inside the page.
- **Letting the Frontend reach declared localhost addresses**: only works for what speaks HTTP (Docker on macOS listens on a Unix socket), and it loosens the page's network policy, which ADR 0009 works to keep tight.
- **Built-in Backends running inside yap's process**: a bit cheaper, but a second kind of Backend, and a crash or hang in one takes yap down.
- **Lines that name their direction by a word (`card {…}`) or by their key (`{"card": …}`)**: shorter, but `to` / `from` says it plainly.
- **Starting the Backend as soon as the Card opens**: simpler, but what it writes before the page has loaded would have to wait somewhere, and a Card the page never shows would run a program anyway.
- **A process per Plugin, speaking JSON-RPC, serving its own page** (`DESIGN.md`, section 6, rejected in ADR 0009): this ADR takes its process but keeps the sandboxed Frontend, and the protocol stays plain JSON lines.

## Consequences

- Installing a Plugin with a Backend is trusting a program, and the install says so.
- yap keeps one process per open Card of such a Plugin, and stops them when Cards close, windows close and yap quits.
- Cards of Plugins with a Backend come back with the Layout. Cards of Plugins without one still don't.
- ADR 0009's "a process per Plugin" stays rejected as the way to draw a Card; a Backend draws nothing.
