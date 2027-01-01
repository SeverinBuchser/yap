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

**Conversation**:
What you and an Agent have said to each other, which the Agent keeps and can resume in a new Session.
_Avoid_: session (that's yap's), chat

**Shell integration**:
The scripts yap injects into zsh, bash and fish so a Session knows when its shell waits at its prompt and what command it runs, and so the shell can start an Agent with a Prompt (ADR 0003).
_Avoid_: hooks (that's Claude Code's), shell plugin

**Program**:
What a Session runs: the user's login shell by default, or any command with its arguments and working directory.
_Avoid_: Command (that's what you run from ⌘P), executable

**Size**:
A Session's grid in rows and columns. The page measures it; the PTY is told so the Program redraws to fit.
_Avoid_: Dimensions, geometry

**Working directory**:
The folder a Session's Program is in right now. yap reads it from the running Program, so it follows `cd`.
_Avoid_: cwd (outside code that talks to the OS)

## Files

**Workspace**:
The Folders a yap window works in: the Search, ⌘P and the History cover them, and its Terminals start in them. A Card can show any file, but a file in the Workspace is named by its path inside its Folder, with a Badge unless it's from the Workspace root. A window opened only to show a file has no Workspace.
_Avoid_: Project, repo (for the Workspace itself)

**Workspace file**:
A file that lists a Workspace's Folders and holds its settings: yap's own (`.yap-workspace`), or one from Cursor or VS Code (`.code-workspace`). A Workspace with one Folder doesn't need one; a Workspace with several does.
_Avoid_: project file, config, settings file (that's where yap's Settings are)

**Settings**:
What you choose for yap in every Workspace: yap's own and those a Plugin declares, side by side. A Workspace file can override any of them except whether yap checks for updates and a Plugin's you-only ones.
_Avoid_: config, preferences, options, plugin config

**Theme**:
A named set of colours for the window, its Cards and its Terminals, made for light or for dark (its `appearance` in a theme file). Your Settings name one Theme, or one for light and one for dark to follow the system.
_Avoid_: colour scheme, skin, palette

**Folder**:
One of the folders that make up a Workspace, anywhere on disk, in a git repository or not, with the submodules inside it. A file in nested Folders belongs to the innermost. Lowercase, a folder is any folder on disk.
_Avoid_: Directory (a Working directory is a Session's), root

**Workspace root**:
The Folder new Terminals start in: the first one a Workspace file lists, or the only one without a file. Every Workspace has one.
_Avoid_: main folder, Project root

**Worktree**:
Another checkout of a repository in a Workspace, made with git's worktrees. It isn't a Folder: it holds the same Folders at another commit, so a file keeps its name and gets a Badge. Worktrees join and leave the Workspace as they're created and removed. One you open yap in is a Folder like any other.
_Avoid_: branch, copy, checkout (that can also be the main one)

**Badge**:
What says where a file is from when it isn't the Workspace root's main checkout: its Folder or submodule, its Worktree, or both. A Folder goes by the name its Workspace file gives it, else by its own.
_Avoid_: prefix, label, tag

**Place**:
One folder a Workspace reads files from: a Folder, a submodule, or a Worktree's copy of either. A file belongs to the innermost Place holding it.
_Avoid_: location, checkout (a Folder outside git is a Place too)

**Change**:
How a file in a Workspace differs from its last commit: added, modified or deleted. A Folder outside git has none.
_Avoid_: Diff (that's how a Change is shown), status

**History**:
The commits of one checkout in a Workspace (a repository, a submodule or a Worktree), newest first, with its uncommitted Changes on top, and the files each commit changed. Narrowed to one file, it's that file's commits; for a Folder below its repository's top, it's that Folder's. A Folder outside git has none, and yap doesn't offer to open one. Its Card is a Built-in Plugin's, `history` (ADR 0016).
_Avoid_: Log (that's git's command), timeline

## Window

**Card**:
One thing shown in the window: a Terminal, a Viewer, a Search, the Find Card, the Settings Card, or a Plugin's Card, such as the History.
_Avoid_: Pane, panel, tab (a tab is how a Card shows in a Stack)

**Settings Card**:
The Card where yap's Settings are changed, built into yap rather than a Plugin: each Setting has a control, in two scopes, You (your settings file) and This Workspace (the Workspace file, when the window has one). Only it and the File menu write those files, and they drop their comments.
_Avoid_: Preferences window, settings page

**Plugin**:
What draws one kind of Card and responds to whoever opened it: a Frontend, and maybe a Backend. It is a Built-in Plugin or one you installed. A command opens its Card with `yap plugin open`, giving it an input, and with `--wait` waits for its response (`docs/plugins.md`).
_Avoid_: extension, add-on, the Claude Code plugin (that's `claude-plugin/`, which gives Claude Code in yap its skill and status line)

**Frontend**:
The part of a Plugin that draws its Card: web code that yap runs in a sandbox, which can do only what yap's plugin interface allows.
_Avoid_: page, UI, view

**Backend**:
The part of a Plugin that yap runs as a program beside each of its Cards, with your rights, and that the Card's Frontend talks to in messages. A Plugin doesn't need one.
_Avoid_: server, worker, helper, process

**Action**:
A button a Plugin adds to the top bar of another kind of Card, declared in its `plugin.json`, which opens the Plugin's Card on what that Card shows, such as the History's on a Viewer of a file in git (ADR 0017). It can give that to the Plugin's Card that's open instead.
_Avoid_: quick access, quick control, shortcut (that's a key), contribution

**Command**:
Something yap does that you search and run by name from ⌘P, after a `>` (⇧⌘P types it), such as reloading the Workspace's environment in every Terminal. Every key yap catches runs one (ADR 0019).
_Avoid_: action (that's a Plugin's button), CLI command (that's `yap …`), Tauri command (that's the bridge between page and Rust)

**Built-in Plugin**:
A Plugin that ships inside yap, such as the History. It can't be uninstalled, and no installed Plugin can take its name.
_Avoid_: core plugin, bundled plugin, default plugin

**Terminal**:
A Card showing one Session, named after what runs in its foreground (`claude`, `zsh`). There can be several; closing one ends its Session.
_Avoid_: Shell (that's one Program a Terminal can run), console

**Viewer**:
A Card showing one file, in a Workspace or not, with its modes (the rendered view, the source, and its Change), its own back and forward history, and a prompt bar that sends Prompts to the Target.
_Avoid_: Editor (Viewers don't save), preview

**Loose Viewer**:
A Viewer opened only to look at a file, its tab title in italics, until you keep it: the next file opened that way closes it and opens at the Home. A file from a command or a ⌘-click opens in a Viewer that isn't loose. A window has at most one.
_Avoid_: preview Viewer, temporary Viewer, Peek (that's the preview over a Terminal)

**Search**:
A Card holding a search field over a Workspace's files and the other Cards it can open (the History, the Find Card, a new Terminal, a Plugin's Card). What you pick replaces it, in the same place. Picking a side of a Card's split button adds one there.
_Avoid_: Palette (that's ⌘P's search, which opens what you pick elsewhere), finder

**Find**:
Looking for text: in what one Card shows, or in the files of the Workspace, from a Card of its own (the Find Card).
_Avoid_: Search (that's a Card, and looks for files by name)

**Split**:
Cards side by side (a row) or on top of each other (a column). Every Split you make is a level of its own.
_Avoid_: Pane, panel

**Stack**:
Cards sharing one place: one is shown, the rest are tabs. The one shown is the one you used last, or a Card opened there since. You make one by dropping a Card onto another, a Card opened at its Home joins one, and a Split becomes one while its Cards don't fit, taking in the Cards of every Stack inside it.
_Avoid_: Tab group, deck

**Home**:
Where a Card goes when it's opened without a place picked (ADR 0018): a tab in the place of the Card used last that isn't a Terminal, or for a Terminal, of the Terminal used last. It skips a place holding the new Card's Opener or a Card something waits on, and when no place is left, the Card splits its Opener's place in half. It follows what you use: you don't choose it.
_Avoid_: default place, pinned place, Target (that's where Prompts go)

**Opener**:
The Card a new Card was opened from: the Terminal a command runs in, the Card whose button, link or Action was used, or the Plugin's Card that asked for it. The new Card never covers it. A command run outside yap, ⌘P, ⌘, and ⇧⌘F have none.
_Avoid_: parent, source, origin

**Layout**:
The Splits and Stacks you arranged. A Split folding into a Stack never changes it, so it comes back when there's room.
_Avoid_: Arrangement, tree (outside code)

**Focus**:
The one Card your keys and ⌘ shortcuts go to, shown highlighted: the Card you used last. A Card a command opens takes it only when the command waits (`--wait`). Closing it passes Focus to the Card that fills its place in the Layout.
_Avoid_: active Card, current Card, selected Card

**Prompt**:
What you send to an Agent from a prompt bar, with the references waiting in it. It goes to the Target, or waits in its queue.
_Avoid_: message, query

**Queue**:
The Prompts waiting for a Terminal while another Program runs there or its Agent is blocked. They go, in order, once it's free.
_Avoid_: backlog, pending

**Reference**:
Something added to a Prompt or a Reply: lines of a file, text quoted from it, a commit, or an Issue.
_Avoid_: attachment, context, mention

**Target**:
The Terminal prompts go to: the one used last, or the one you picked in a prompt bar. A prompt bar can send to a new Terminal instead, right or below its Card, picked in the same list; once it starts, it's the Target.
_Avoid_: active terminal, current terminal

**Reply**:
What you send back to an Agent waiting on a Card (`yap … --wait`), from its prompt bar while it waits: Done, or text with the References you added.
_Avoid_: answer, response, feedback

**Peek**:
A small preview of a file, shown when you hover its path in the terminal, before it becomes a Card.
_Avoid_: Tooltip, popover, quick look

## Forges

**Forge**:
Where a repository and its Issues are kept: GitHub or GitLab, at github.com and gitlab.com or on a server of their own.
_Avoid_: provider, platform, host (that's the server's name), remote (that's git's)

**Issue**:
One of the issues of a repository on a Forge, as the issues Plugin's Card shows it. It stays on the Forge: yap only reads it.
_Avoid_: ticket, task, bug

## App

**Self-update**:
yap replacing its own install with a newer release, checked against the release's checksums, then restarting into it when you say so.
_Avoid_: upgrade, auto-update
