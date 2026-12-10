# Built-in Plugins ship inside yap

ADR 0009 says "in the end yap's own Cards become Plugins too". The first step is Plugins that ship with yap, written to the same interface as any other: **Built-in Plugins** (#32). The first is a list of Docker's containers.

Each is a folder under `plugins/` at the repository's root, in exactly the format of an installed Plugin: `plugin.json`, `index.html` and `plugin.js`. A build script in `yap-core` embeds every such folder in yap's binary, so adding a Built-in Plugin is adding a folder, with no Rust to touch. A dev build reads them from `plugins/` instead, so a page can be worked on without building again.

Their Backend is yap's own binary: `plugin.json` names `["yap", "backend", "docker"]`, and a Backend's program `yap` is always the binary that runs (ADR 0013). `yap backend <name>` runs the Rust code for it and speaks the same JSON lines as any Backend.

A Built-in Plugin is trusted and always there:

- `yap plugin list` lists it as built in; it needs no install, and asks nothing.
- `yap plugin uninstall` refuses it, and `yap plugin install` refuses its name, so it can't be shadowed by accident. An installed Plugin of that name, from before the Built-in Plugin took it, is not opened.
- It's listed in the Search and ⌘P, and its Cards come back with the Layout, as any Plugin's with a Backend.
- It's versioned with yap and written for its current interface.

## Considered Options

- **Bundling them as resources beside the binary**: two layouts to find them in, a macOS bundle and a Linux install of one binary, where embedding works the same on both. yap already embeds its built-in content this way: the Aura Theme, the shell integration, and its Claude Code plugin.
- **Installing them into yap's own folder on first start**: they could then be removed or overwritten, and would go stale when yap updates.
- **A native Backend: Rust inside yap's process, named `"builtin:docker"`**: cheaper, but a second kind of Backend, and a crash or hang in it takes yap down (ADR 0013).

## Consequences

- Built-in Plugins test the same path as everyone else's: the sandboxed page, and a Backend in a process of its own.
- A Built-in Plugin's name is reserved: a new one can shadow a Plugin you installed under that name.
- `yap backend <name>` is part of the CLI, though only yap runs it.
