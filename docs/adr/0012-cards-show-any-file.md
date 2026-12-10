# Cards show any file; the Workspace bounds the search

ADR 0004 and #9 made the Workspace a wall: yap read nothing outside its Folders, and the CLI refused a path outside them. But Agents write logs, temp files and plans outside the repository, and you want to see those as easily (#24). Now a Card shows any readable file on disk, and the Workspace bounds only what yap goes looking for: the Search, ⌘P, Find in the Workspace, the History and Changes.

A file outside the Workspace is named by its path, with `~` for your home folder, and has no Badge: a leading `~` or `/` says where it is. A file no window's Workspace holds opens in the window used last. With no window open, it opens a window without a Workspace, as VS Code's empty window, which has only Viewers and isn't saved.

## Considered Options

- **Keep the wall**: simple, but `yap open /tmp/plan.md` from an Agent fails, and so does a link a Terminal prints to a file in `~`.
- **A denylist** (such as `~/.ssh`): looks like protection, but yap runs as you, and any Agent in it can already read those files.
- **Open the file's folder as a Workspace when no window holds it**: `yap open ~/notes/todo.md` would make `~/notes` a Workspace, which is rarely what you want.

## Consequences

- yap refuses only what isn't a readable file: a folder (`yap <folder>` opens it as a Workspace), a device, socket or pipe, or a file it can't read.
- An outside file's Viewer is watched while it's open, and saved with the Layout, as a Workspace file's is.
- `yap history <outside file>` fails: the History reads only the Workspace's repositories.
- A window can have no Workspace (#20 said every window has one). Opening a Workspace with ⌘O in it makes it that Workspace's window: the new window takes its place, and the Cards it had close with it.
- `yap open` with yap not running starts it as the Dock does, with every window that was open, and then shows the file by the same rules.
- A file saved with the Layout that's gone when the Layout comes back shows a Card saying so.
