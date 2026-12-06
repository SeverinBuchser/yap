# Agents drive yap through a CLI over a localhost endpoint, as in wat

Agents are yap's main users, alongside you (issue #2), and they work through shell commands. So yap is driven by a `yap` CLI (issue #5), built as wat's is (wat's ADR 0002). The app and the CLI are one binary: with no arguments it is the app, as Finder and the Dock start it; with arguments it is the CLI. The CLI reaches the running app over HTTP on `127.0.0.1:4787`, a fixed port (`YAP_PORT` overrides it for tests), and holding that port is what keeps yap to one instance. When the port doesn't answer, the CLI starts the app (`open` on its bundle, else the binary with no arguments) and waits for it. A command that waits for you (#6) holds its one request open until you answer.

The endpoint takes only `127.0.0.1` and `localhost` Hosts on its port, which stops DNS rebinding. It takes only `application/json` bodies, which forces a CORS preflight, so no web page can post to it. It has no token, although `yap terminal --run` runs commands: what's left is another local process, which can already run any command itself.

## Considered Options

- **A token in a file only you can read**: it guards against nothing a local process couldn't do anyway, and every command must find and read it.
- **A Unix socket**: no Host or CORS concerns, but it's unlike wat, and plugins' pages (#14) couldn't reach it with `fetch`.
- **A port written to a file at startup**: survives a taken port, but every command reads it, and a stale file after a crash points nowhere.

## Consequences

- A second yap (a dev build next to an installed one) can't bind the port and says so. Run one of them with `YAP_PORT`.
- Commands place their Cards without knowing who called them: every Card the CLI opens becomes a tab on the Card used last.
- The CLI is on PATH through a `~/.local/bin/yap` symlink to the app's binary (#16), or `npm run link` for a dev build.
