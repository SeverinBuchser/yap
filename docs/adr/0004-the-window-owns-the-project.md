# The window owns the Project, not a Terminal

ADR 0002 made the Project the git repository of the Session's Working directory, read from the running Program so it followed `cd`. That let one Terminal decide what every other Card saw. A `cd` in one Terminal changed the search and the Viewers, and new Terminals started wherever the last one had gone. With several Terminals and Agents driving yap through its CLI (issue #5), a Terminal is one view among others and controls nothing outside itself. So the window owns the Project instead. It is the folder yap was opened with (`yap <folder>`, `yap .`), or its git repository. When yap starts from Finder or the Dock, every window that was open when it quit comes back (#11, #20), else the Workspace whose window closed last, else your home folder, each skipped if it no longer opens. The Search, ⌘P, Find in the Workspace and the History read only it, though a Card can show any file (ADR 0012), and every new Terminal starts in its root.

## Considered Options

- **Follow the Terminal** (ADR 0002): the Project changes under the Viewers when you `cd`, and with several Terminals it's whichever you used last.
- **A Project per Terminal**: each Viewer would belong to the Terminal it came from, which ties views together that you arrange freely.

## Consequences

- `cd` in a Terminal changes only that Terminal. A path it prints (a link, a Peek) still resolves against its own Working directory.
- Opening another folder opens another window (#20), by `yap <folder>` or `yap <file>.yap-workspace`, or with ⌘O's system dialog. A Workspace is open in one window at most, so opening it again brings that window forward. Only bare `yap` and ⌘O open a folder; `yap open` shows files (#10). Each window has its own Layout, Target and zoom, saved and restored on its own. There is no ⌘N: a window is a Workspace's, except the one `yap open` makes to show a file when none is open (ADR 0012), which ⌘O turns into a Workspace's.
- On macOS, closing the last window leaves yap running, and its endpoint answering, until ⌘Q; the Dock icon then reopens the Workspace whose window closed last, else your home folder. On Linux, closing the last window quits yap.
- A command that starts yap (`yap <folder>`) opens just that Workspace. Finder, the Dock and a launcher's `--last` bring back the windows open at quit.
- With no window open, `yap history` and `yap terminal` fail saying so; `yap <folder>` opens one.
- A command run in a Terminal acts on that Terminal's window. Run elsewhere, it acts on the window whose Workspace holds its path, else the window used last (#20). A file no window's Workspace holds opens in the window used last (ADR 0012).
- Workspaces (#9) replace the Project with several Folders, still owned by the window.
