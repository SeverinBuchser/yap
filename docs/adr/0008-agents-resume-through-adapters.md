# Each Terminal's Agent resumes its Conversation, through an adapter per Agent

When yap opens again, each Terminal that ran an Agent resumes its own Conversation (issue #11), even when several run the same Agent in the same folder. Saving and restoring know no particular Agent. An adapter per Agent answers two questions: which Conversation does this process have, and which command resumes it? yap asks when an Agent starts and whenever its Agent state changes, so the answer is already saved if yap crashes.

Claude Code has the only adapter. It matches the Terminal's process with the ones `claude agents --json` lists, and resumes with `claude --resume <id>`. The other Agents whose docs we read can't say which Conversation a process has without a hook or plugin in their own configuration, which yap leaves alone (ADR 0006). Their Terminals come back as shells.

## Considered Options

- **`claude --continue`**: needs no ID, but two Terminals in one folder would resume the same Conversation.
- **A `SessionStart` hook in yap's plugin**: hears of `/clear` at once, but a `claude -p` that an Agent runs may report too, and whether you'd have to approve the hook is undocumented.
- **Reading `~/.claude/sessions`**: cheap, but undocumented.
- **Hooks in Codex's and Gemini CLI's configuration, or a plugin in Amp's folder**: more Agents would resume, but yap would be editing files you own.

## Consequences

- After `/clear`, yap knows the new Conversation once the Agent state changes. Until then it would resume the old one; the new one is still empty.
- The flags you started Claude with aren't passed again. So a resumed Claude never bypasses permissions unless you ask for it.
