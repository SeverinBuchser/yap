# A Terminal knows what it runs through shell integration

A prompt sent to a Terminal must start an Agent when a shell waits at its prompt, go to the Agent when one runs, and go nowhere when another Program runs or you are typing at the shell (issue #3). yap injects shell integration into zsh, bash and fish without touching your dotfiles, as Ghostty and VS Code do. For zsh it points `ZDOTDIR` at its own folder, which restores yours and sources your files first; bash gets an `--rcfile` that sources your `~/.bashrc`. A setting turns this off.

The scripts print marks (OSC 133) when the shell shows its prompt and when it starts a command, with the command line. A Session answers one question, "what are you running?": a shell at its prompt, an Agent, or a shell running another Program. It answers from the marks first. Where there are none (a bash started inside zsh, ssh, a shell without a script), it falls back to the name of the process running in the PTY, matched against known shells and Agents. Later the Agent can report itself (hooks, OSC 7501, issue #7).

The shell, not yap, decides whether its line is free. The integration binds a key that yap presses after writing the prompt to a file. If the line is empty, the shell runs `<agent> '<prompt>'`. If you've typed something, it leaves the line alone and prints a mark saying so. yap-core reads marks only, never the screen.

## Considered Options

- **Process names alone**: no setup, but yap can't tell a shell at its prompt from one with a half-typed line, and it never sees a command's full line.
- **A wrapper `claude` on PATH that announces itself**: misses an Agent started by full path, an alias or npx.
- **A line in your `.zshrc`** (`source <(yap shell-integration zsh)`): explicit, but nothing works until you add it.
- **The page reads the cursor from xterm.js**: a decision about Sessions in the page, against ADR 0001.
- **yap-core keeps its own copy of the screen**, with a terminal-parsing crate: every byte parsed twice, only to find the cursor.

## Consequences

- In a Terminal, `ZDOTDIR` is yap's folder until the integration restores it in `.zshenv`.
- A shell you start inside a Terminal gets no integration, so it falls back to process names.
- yap-core scans the PTY's output for marks as it streams. The page still gets every byte.
