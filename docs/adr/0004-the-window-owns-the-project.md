# The window owns the Project, not a Terminal

ADR 0002 made the Project the git repository of the Session's Working directory, read from the running Program so it followed `cd`. That let one Terminal decide what every other Card saw. A `cd` in one Terminal changed the search and the Viewers, and new Terminals started wherever the last one had gone. With several Terminals and Agents driving yap through its CLI (issue #5), a Terminal is one view among others and controls nothing outside itself. So the window owns the Project instead. It is the folder yap was opened with (`yap <folder>`, `yap .`), or its git repository. When yap starts from Finder or the Dock, it is the one open last (#11), or your home folder if that no longer opens. Every Card opens files from it, the CLI refuses paths outside it, and every new Terminal starts in its root.

## Considered Options

- **Follow the Terminal** (ADR 0002): the Project changes under the Viewers when you `cd`, and with several Terminals it's whichever you used last.
- **A Project per Terminal**: each Viewer would belong to the Terminal it came from, which ties views together that you arrange freely.

## Consequences

- `cd` in a Terminal changes only that Terminal. A path it prints (a link, a Peek) still resolves against its own Working directory.
- Opening another folder opens another window (#20). A Workspace is open in one window at most, so opening it again brings that window forward. Only bare `yap` opens a folder; `yap open` shows files (#10).
- A command run in a Terminal acts on that Terminal's window. Run elsewhere, it acts on the window whose Workspace holds its path, else the window used last (#20). A file no window's Workspace holds opens in the window used last (ADR 0012).
- Workspaces (#9) replace the Project with several Folders, still owned by the window.
