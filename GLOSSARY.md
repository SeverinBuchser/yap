# yap

A terminal for running Claude Code, with plugins.

Terms are added here as they're settled (see `/domain-modeling`), before code names them.

## Terminal

**Session**:
One Program running in its own PTY, whose output yap draws and whose input yap sends. It ends when the Program exits.
_Avoid_: Process, shell (for the Session itself), pty (in identifiers above the PTY layer)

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
The folder yap opens files from: the git repository the Session's Working directory is in, or the Working directory itself when it isn't in one. Files are named by their path inside it, and yap reads nothing outside it.
_Avoid_: Workspace, repo (for the Project itself)

**Change**:
How a file in a Project differs from its last commit: added, modified or deleted. A Project outside git has none.
_Avoid_: Diff (that's how a Change is shown), status

## Window

**Card**:
One thing shown in the window: the terminal, or a Viewer.
_Avoid_: Pane, panel, tab (a tab is how a Card shows in a Stack)

**Viewer**:
A Card showing one file of a Project, with its modes (the rendered view, the source, and its Change), its own back and forward history, and a prompt bar for the Session.
_Avoid_: Editor (Viewers don't save), preview

**Split**:
Cards side by side (a row) or on top of each other (a column). Every Split you make is a level of its own.
_Avoid_: Pane, panel

**Stack**:
Cards sharing one place: one is shown, the rest are tabs. You make one by dropping a Card onto another, and a Split becomes one while its Cards don't fit, taking in the Cards of every Stack inside it.
_Avoid_: Tab group, deck

**Layout**:
The Splits and Stacks you arranged. A Split folding into a Stack never changes it, so it comes back when there's room.
_Avoid_: Arrangement, tree (outside code)

**Peek**:
A small preview of a file, shown when you hover its path in the terminal, before it becomes a Card.
_Avoid_: Tooltip, popover, quick look
