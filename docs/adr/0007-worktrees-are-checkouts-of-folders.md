# Worktrees are checkouts of Folders, and Badges say where a file is from

A Workspace (#9) holds several Folders, their submodules, and the Worktrees that Agents create and remove while you work, so many files share a path. A file is identified by its Worktree, its Folder and its path inside that Folder. A Worktree isn't a Folder: it's another checkout of the Folders already there. A file's name is its path alone, and a Badge says where it's from unless that's the main checkout of the Workspace root. So no file's name changes when a Worktree or a Folder joins or leaves.

## Considered Options

- **Each Worktree as a Folder, with Folder names as prefixes** (as VS Code does): an Agent creating a Worktree would turn `src/main.rs` into `yap/src/main.rs` everywhere, until it's removed.
- **A prefix only on Worktree files**: puts the Worktree and the Folder in one name, and still doesn't tell a submodule's `file.txt` from the root's in a tab, which shows only the last part of a path.
- **Absolute paths**: unambiguous, but too long to read in a tab or the search.

## Consequences

- A name with its Badge isn't a path. A Reference sent to an Agent uses a real one: relative to the Agent's Working directory when the file is inside it, else absolute.
- A Worktree joins only when its repository's main checkout is in the Workspace. yap opened in a Worktree shows only that Worktree.
- yap reads Worktrees anywhere on disk, because git lists them as part of a repository in the Workspace.
