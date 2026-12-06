# Agents report their state through the terminal, and get yap's skill only inside yap

yap shows each Agent's state (issue #7) and teaches Agents its CLI with a skill (issue #8), without installing anything into your Agent's own configuration. State comes from OSC 7501, the Program Status Protocol, which Claude Code (2.1.295+) speaks when a terminal says it supports it. yap-core answers Claude Code's startup query and reads its reports from the PTY output, as it reads shell integration marks (ADR 0003). The states are the Agent's own words: idle, working, blocked, done, error. The skill ships in a Claude Code plugin bundled with yap. yap sets `CLAUDE_CODE_PLUGIN_DIRS` in each Terminal's environment to that plugin, so only a Claude started inside yap loads it, and a Claude started anywhere else never sees it.

## Considered Options

- **Hooks** (`Stop`, `PermissionRequest`, `UserPromptSubmit` running `yap state`): they cover older Claude Code versions, but must be installed and must know their Terminal, and every Agent needs its own.
- **A plugin installed globally, or hooks written into `~/.claude/settings.json`**: they reach every Claude on the machine, not only those in yap, and yap would be editing a file you own.
- **`CLAUDE_CODE_PLUGIN_DIRS` alternatives**: `--plugin-dir` and `--settings` are flags, which you'd have to type. `CLAUDE_CONFIG_DIR` replaces all of `~/.claude`, including your login.
- **The glyph Claude Code puts in the terminal title**: undocumented, and it says less.

## Consequences

- An Agent that doesn't speak OSC 7501 shows no state. One that learns it later works without a change to yap.
- Claude Code older than 2.1.295 shows no state.
- If you set `CLAUDE_CODE_PLUGIN_DIRS` yourself, yap appends its plugin to it.
- Whether Claude's background sessions (`claude --bg`, agent view) see the variable is unknown: their supervisor may have started outside yap.
