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
