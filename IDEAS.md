# yap: ideas

Features yap might grow. Nothing here is designed or decided. An idea that gets worked out moves into `DESIGN.md` or an ADR in `docs/adr/`.

## Local script interface

A Card listing the scripts a Project defines, so you can run one without remembering its name or typing it.

- Read them from the files that already define them: `package.json` scripts, `Makefile` targets, `justfile` recipes, `Cargo.toml` aliases, executables in `scripts/`.
- Running one opens a Terminal whose Program is that script, in the Project's folder.
- Open questions: does a finished script's Terminal stay open to show its output and exit code? Can you pin the ones you run often? Should an Agent be able to see and start them too?

## Importing themes

Turning a theme from another tool into a yap Theme file (ADR 0011), so you can keep the one you already have.

- VS Code's and Cursor's themes (`workbench.colorCustomizations`, `tokenColors` and the `terminal.ansi*` colours), iTerm2's `.itermcolors` files, and Ghostty's theme files, which are plain `palette = 4=#...` lines.
- A command such as `yap theme import <file>`, which writes a file into `~/.config/yap/themes/`.
- Open questions: which of yap's colours does a terminal-only theme leave out, and which Aura colours stand in? Does an imported Theme keep its source's name?

## Docker interface

A Card showing the Docker containers on the machine, or the ones the Project's `compose.yaml` starts.

- Each container with its status, image and ports; start, stop and restart it.
- Open its logs, or a shell inside it (`docker exec`), as a Terminal.
- Open questions: talk to the Docker socket directly or shell out to the `docker` CLI? Limit it to the Project's compose services, or show everything? What about Podman and OrbStack?

## GitHub Issues Plugin

A Plugin whose Card shows the GitHub issues of the Project's repository.

- Each issue with its number, title, labels and assignee; filter by label or state, and open one to read its body and comments.
- An Agent could open the Card on an issue with `yap plugin open`, and with `--wait` get your pick back, such as the issue to work on next.
- Open questions: shell out to `gh`, which already holds the login, or call the API itself? Write as well as read: comment, label, close? Pull requests too, and GitLab for repositories hosted there?

## Claude Code's IDE connection

yap as the IDE that Claude Code's `/ide` connects to, so Claude knows what you're looking at in yap.

- An IDE runs an MCP server over a WebSocket on `127.0.0.1` and announces it in `~/.claude/ide/<port>.lock`, with a token. A Claude started in the IDE's own terminal finds it through `CLAUDE_CODE_SSE_PORT`.
- Share the Viewer's selection (`selection_changed`), so you can select lines and ask about them in Claude's own input. Today, References only go through yap's prompt bar.
- Insert a mention (`at_mentioned`): the Reference bubble puts `@path#L3-5` into Claude's input.
- Later, review an edit before it's written (`openDiff`): this needs a view of the proposed edit, with accept and reject.
- Leave out diagnostics and running notebook code: yap has no language server and no Jupyter kernel.
- The protocol isn't a supported public API, so a Claude Code update could break it. [claudecode.nvim's notes](https://github.com/coder/claudecode.nvim/blob/main/PROTOCOL.md) are reverse-engineered, and untested with yap.
- Open questions: does Claude still ask for edit approval in the terminal when the IDE doesn't offer `openDiff`? One port per Terminal, so only the Target gets the selection? Is a lock file in `~/.claude` fine, given that ADR 0006 leaves the Agent's configuration alone?

## Recent Workspaces in the Dock

Right-clicking yap's Dock icon lists the Workspaces you opened most recently. Picking one opens it.

## Plugins' Cards in the Search

Open a Plugin's Card by hand, from the Search, as you open the History. At first only `yap plugin open` opens one (#14), because wat's Card needs a Round to show.

## Other apps' themes

Read a theme from VS Code, iTerm2 or Ghostty as a yap Theme (#22). They'd give the Terminal's colours but not the window's, so those would come from Aura's Theme of the same kind, or by hand.

## A text editor

Edit a file in yap, in its Viewer, instead of opening another editor: the settings file (#23), a Workspace file, a file an Agent showed you. Open questions: how much of an editor it is (syntax colours, find and replace, several cursors), and what happens when an Agent changes the file while you edit it.

## A text editor in yap

An editing mode for the Viewer, so a file opens in yap itself and not in another app.

- The first use is your settings file: the Settings Card's "Edit settings.json" link would open it in yap rather than in your system's text editor, which on Linux is often the wrong app for a `.json` file.
- Open questions: edit any file, or only the ones yap owns? Which keys and features does it need before it stops being a toy: undo, search and replace, syntax highlighting it already has?

## Shortcut overview

A list of yap's keyboard shortcuts, so you can find one without reading the docs.

- Every shortcut, in the keys of your platform: ⌘P on macOS, Ctrl+Shift+P on Linux.
- The window's shortcuts (⌘P, ⇧⌘F, ⌘W, ⌘D…) and each kind of Card's own keys, such as a Viewer's Esc, Tab and ← →, grouped by where they work.
- Written from the table of Commands that the key handling reads (ADR 0019), so the list can't drift from what the keys do.
- Open questions: a Card of its own, or an overlay over the window, as `?` or ⌘/ opens in other apps? Can you change a shortcut from it later?
