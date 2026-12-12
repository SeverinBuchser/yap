# Commands run from ⌘P, and the first reloads the environment

Some things yap does have only a key (split right, move Focus) and some nothing at all. Editing the Workspace's env file reaches only Terminals opened afterwards (#10): a shell that's already open keeps the old variables until you close it, along with the Agent or Conversation it holds. So yap gets **Commands**: things it does, which you search and run by name, as in VS Code's Command Palette. The first reloads the Workspace's environment in every open Terminal.

## Where Commands live

- **In ⌘P, behind `>`.** Typing `>` first in ⌘P turns its list into Commands. ⇧⌘P opens ⌘P with `>` typed. ⌘P's placeholder mentions `>`, so it can be found. Commands aren't in the Search Card: a Command doesn't open a Card, so it has nothing to replace the Search with.
- **One table.** Every Command is a row in one table in the page, with its name, an optional key, and the kind of Card it needs, if any. `keys.js` dispatches keys from that table, so every key yap catches is a Command, and the Shortcut overview (IDEAS.md) can later list the same table. The key shows beside the Command in ⌘P.
- **Only what applies.** The `>` list shows the window-wide Commands and those that apply to the Card that had Focus when ⌘P opened. Commands run recently sort first. That order is forgotten when yap restarts.
- **yap's own only.** Plugins declaring Commands, as they declare Actions (ADR 0017), and running a Command from the CLI (for an Agent) could come later, each with its own ADR.

## Reload the Workspace's environment

1. **What reloads.** The Workspace file's `environment.variables` and its env file, read again, with the precedence a new Terminal gets: `variables` wins over the file. yap's own variables still can't be overridden.
2. **Nothing is typed.** yap bumps a count, and the Shell integration (ADR 0003), which runs at every prompt, sees it at the shell's next prompt and loads the variables there. Nothing appears in the Terminal or its shell's history.
3. **Gone variables are unset.** The Shell integration remembers which names yap set. One that's gone from the environment since is unset. A name yap didn't set, from the dotfiles or exported by hand, is never touched. One you exported by hand over a yap variable of the same name takes the file's value again: reloading asks for the file's values.
4. **A busy Terminal waits.** A Terminal whose shell isn't at its prompt, because an Agent or another Program runs in it, reloads at its next prompt. The Program already running keeps its variables: no process's environment can be changed from outside. A Terminal without Shell integration (a Program that isn't zsh, bash or fish) can't be reached.
5. **Running it again** while Terminals still wait replaces the reload they wait for; it doesn't queue a second.
6. **What it says.** When every Terminal reloaded, a toast: "Reloaded the environment in 4 Terminals". When some wait or can't be reached, a notice that names them ("Terminal 2 (claude) reloads at its next prompt. Terminal 5 (vim) has no shell integration."), updates as they reload, and goes once none wait.
7. **Only when you run it.** yap doesn't reload when the Workspace file or env file changes.

## Considered Options

- **Commands mixed into ⌘P's results**: one list, but files and Commands with similar names compete.
- **A search of its own**: another overlay to build and learn, for what VS Code's `>` already teaches.
- **Starting with the reload alone**, adding Commands one at a time: a smaller first change, but keys.js and the Commands would stay two lists that drift.
- **Typing `set -a; . file; set +a` into each Terminal**: visible, lands in the shell's history, and breaks a Program that isn't a shell.
- **Skipping busy Terminals**: a Terminal running Claude would keep the old variables after Claude exits, which is #10 again.
- **Reloading when the file changes**: variables, half-written edits among them, would change under a shell and an Agent's next tool call without you deciding. It could be a setting later.
- **Another word than Command** (Verb, Task): no clash with the CLI's commands, but unfamiliar.

## Consequences

- The Glossary gains **Command**. `yap …` invocations are **CLI commands**, and the bridge between page and Rust **Tauri commands**.
- `keys.js` stops matching keys by itself and reads the table of Commands.
- The Shell integration for zsh, bash and fish gains a step at each prompt: compare yap's count with the one it last loaded, and if it's newer, read the variables yap hands it and unset the names that are gone.
- yap tracks, per Terminal, whether it has loaded the latest environment, so the notice can name the ones that wait.
- A new Terminal still reads the environment when it opens, as before.
