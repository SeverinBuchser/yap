# yap

A terminal for running Claude Code, with plugins.

Terms are added here as they're settled (see `/domain-modeling`), before code names them.

## Terminal

**Session**:
One Program running in its own PTY, whose output yap draws and whose input yap sends. It ends when the Program exits.
_Avoid_: Process, shell (for the Session itself), pty (in identifiers above the PTY layer)

**Agent**:
A coding agent (Claude Code, Codex, Gemini CLI…) that you start in a Terminal.
_Avoid_: assistant, bot

**Agent state**:
What an Agent is doing, in the words it reports: idle (free, waiting for a Prompt), working, blocked (it needs you: a permission, a question, a sign-in, or a Reply), done (its turn ended; idle once you've seen it), or error (its turn failed).
_Avoid_: status, waiting, needs input

**Shell integration**:
The scripts yap injects into zsh, bash and fish so a Session knows when its shell waits at its prompt and what command it runs, and so the shell can start an Agent with a Prompt (ADR 0003).
_Avoid_: hooks (that's Claude Code's), shell plugin

**Program**:
What a Session runs: the user's login shell by default, or any command with its arguments and working directory.
_Avoid_: Command (clashes with Tauri commands), executable

**Size**:
A Session's grid in rows and columns. The page measures it; the PTY is told so the Program redraws to fit.
_Avoid_: Dimensions, geometry

**Working directory**:
The folder a Session's Program is in right now. yap reads it from the running Program, so it follows `cd`.
_Avoid_: cwd (outside code that talks to the OS)

## Files

**Project**:
The folder a yap window works in: the git repository it was opened in, or that folder outside git. Its Cards open files from it, named by their path inside it, and new Terminals start in it. yap reads nothing outside it.
_Avoid_: Workspace, repo (for the Project itself)

**Change**:
How a file in a Project differs from its last commit: added, modified or deleted. A Project outside git has none.
_Avoid_: Diff (that's how a Change is shown), status

**History**:
A Project's commits, newest first, with its uncommitted Changes on top, and the files each commit changed. Narrowed to one file, it's that file's commits. Read from git; a Project outside git has none.
_Avoid_: Log (that's git's command), timeline

## Window

**Card**:
One thing shown in the window: a Terminal, a Viewer, the History, or a Search.
_Avoid_: Pane, panel, tab (a tab is how a Card shows in a Stack)

**Terminal**:
A Card showing one Session, named after what runs in its foreground (`claude`, `zsh`). There can be several; closing one ends its Session, and yap quits when the last one ends.
_Avoid_: Shell (that's one Program a Terminal can run), console

**Viewer**:
A Card showing one file of a Project, with its modes (the rendered view, the source, and its Change), its own back and forward history, and a prompt bar that sends Prompts to the Target.
_Avoid_: Editor (Viewers don't save), preview

**Search**:
A Card holding a search field over a Project's files and the other Cards it can open (the History, a new Terminal). What you pick replaces it, in the same place. Picking a side of a Card's split button adds one there.
_Avoid_: Palette (that's ⌘P's search, which opens what you pick elsewhere), finder

**Split**:
Cards side by side (a row) or on top of each other (a column). Every Split you make is a level of its own.
_Avoid_: Pane, panel

**Stack**:
Cards sharing one place: one is shown, the rest are tabs. You make one by dropping a Card onto another, and a Split becomes one while its Cards don't fit, taking in the Cards of every Stack inside it.
_Avoid_: Tab group, deck

**Layout**:
The Splits and Stacks you arranged. A Split folding into a Stack never changes it, so it comes back when there's room.
_Avoid_: Arrangement, tree (outside code)

**Prompt**:
What you send to an Agent from a prompt bar, with the references waiting in it. It goes to the Target, or waits in its queue.
_Avoid_: message, query

**Queue**:
The Prompts waiting for a Terminal while another Program runs there or its Agent is blocked. They go, in order, once it's free.
_Avoid_: backlog, pending

**Reference**:
Something added to a Prompt or a Reply: lines of a file, text quoted from it, or a commit.
_Avoid_: attachment, context, mention

**Target**:
The Terminal prompts go to: the one used last, or the one you picked in a prompt bar.
_Avoid_: active terminal, current terminal

**Reply**:
What you send back to an Agent waiting on a Card (`yap … --wait`), from its prompt bar while it waits: Done, or text with the References you added.
_Avoid_: answer, response, feedback

**Peek**:
A small preview of a file, shown when you hover its path in the terminal, before it becomes a Card.
_Avoid_: Tooltip, popover, quick look
