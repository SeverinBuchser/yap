---
name: yap
description: Show the user a file or commit in yap, the terminal you run in, and wait for their Reply. Use when you point the user at a file you wrote or a commit you made, or when you need their Reply on something you show before you can go on.
argument-hint: "open <path> | plugin open <name> [--input <json>] [--wait [--message <text>]]"
---

# yap

You run inside yap, a terminal that shows the user's Workspace beside you: files as Viewers, and the History of its commits. A Workspace is one or more folders, with their submodules and git worktrees. The `yap` command opens them in the window of the Terminal you run in. Paths are relative to your working directory. `yap open` takes any readable file on disk, in the Workspace or not (a log, a plan in `/tmp`). The History is a Plugin's Card, opened with `yap plugin open history`: its input is JSON, `{"path":…,"commit":…}`, each optional, and takes only files in the Workspace, by their absolute path.

## Point the user at your work

When you tell the user to look at a file you wrote or a commit you made, open it as well, and go on without waiting:

```sh
yap open src/auth.rs                      # the file, as a Viewer
yap open /tmp/plan.md                     # a file outside the Workspace works too
yap plugin open history --input '{"commit":"3f2a9c1"}'              # the History, with that commit selected
yap plugin open history --input '{"path":"'"$PWD"'/src/auth.rs"}'   # the commits that changed one file
yap plugin open history --input '{"path":"'"$PWD"'"}'               # the commits of the checkout you're in
```

The History says in its Card when it can't show what you asked, such as a commit that doesn't exist.

`yap open` shows files only: a folder, or a Workspace file to open as the Workspace, is for the user to open with `yap <path>`, and a device, socket or pipe can't be shown. `yap save <file>.yap-workspace` saves the Workspace as a Workspace file: run it only when the user asks.

Open only what you point at, so the user's window doesn't fill with tabs. Each command prints nothing and exits 0; on failure it exits 1 and says why on stderr.

## Wait for the user's Reply

When you need the user's Reply on something you show before you can go on, add `--wait` and say what you ask with `--message`:

```sh
yap open src/auth.rs --wait --message 'Is this login flow what you want?'
yap plugin open history --input '{"commit":"3f2a9c1"}' --wait --message 'Ready to push?'
```

Run it as a background command with no timeout: it blocks until the user replies, which can take minutes or hours. The reply bar of that Card shows your message; the user can select lines or a commit to add references, then type a Reply or press Done. Branch on what it prints:

| Output | Meaning |
|--------|---------|
| `{"kind":"done"}` | The user is done with it and has nothing to add: go on. |
| `{"kind":"reply","text":"…","references":[…]}` | The user's Reply. Each reference names a `path` with `lines` (`"12-18"`) or a `quote`, or a `commit` (`uncommitted` for the uncommitted Changes; with a `path` when it's in another checkout): act on the text where they point. |
| `Closed: …` | The user closed the Card without replying: ask them in the chat before showing it again. |

Exit 1 means yap quit or couldn't be reached. Exit 2 means the command line was wrong: `yap help` lists the commands.
