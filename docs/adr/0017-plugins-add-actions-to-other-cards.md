# Plugins add Actions to other Cards

The History can show one file's History, so a Viewer had a History button, and a Terminal had one for the whole Workspace. Both were written into yap's page for the History alone, after it became a Plugin (ADR 0016). Any Plugin may have something to show about what another Card shows: a file's History, a Markdown file's outline, a test file's last run. So a Plugin declares **Actions**: buttons yap adds to the top bar of another kind of Card, which open the Plugin's Card on what that Card shows.

An Action is data in `plugin.json`, not code:

```json
"actions": [{
  "on": "viewer",
  "when": ["git"],
  "icon": "history",
  "title": "The History of {name}{badges}",
  "input": { "root": "{root}", "path": "{path}" },
  "reuse": true
}]
```

- **`on`**: the kind of Card its button goes on. Only `viewer` for now, with the slots `{root}`, `{path}`, `{name}` and `{badges}`.
- **`when`**: what must hold of that Card for the button to show. Only `git`, the file being in git.
- **`icon`**: one of yap's icons, by name. One yap doesn't know shows as a Plugin's.
- **`title`** and **`input`**: the tooltip, and the input the Plugin's Card is opened with, with the Card's slots filled in, in every string. It's the input `yap plugin open --input` takes, so the Plugin needs nothing new to be opened by one.
- **`reuse`**: the Plugin's choice. With it, the Plugin's Card that's open in the window, if one is, gets the input and comes forward: its Backend reads `{"from":"action","message":…}`, or without a Backend its Frontend's `open` is called again. Without it, every use opens a new Card.

yap checks Actions when it reads `plugin.json`: a kind of Card, a `when` or a slot it doesn't know, or an icon that isn't a name, makes the Plugin one that can't be opened, which `yap plugin list` says. Actions show only on the Cards' top bars, not in the Search or ⌘P. On a narrow Card, two or more fold into one button that fans them out, as the split button does; one stays a button.

The History is the first Plugin with one: its Action on a Viewer of a file in git shows that file's History, in the History Card that's open if there is one. The Terminal's History button goes: the History opens for the Workspace from the Search and ⌘P.

## Considered Options

- **The Plugin's Frontend drawing its own buttons**: it runs only while one of its Cards is open, so it couldn't add a button to a Viewer when no History is open.
- **An icon as SVG in `plugin.json`**: a Plugin's markup would be drawn in yap's own page, which ADR 0009 keeps every Plugin out of.
- **Actions in ⌘P too** ("History of auth.rs" while a Viewer has the Focus): more to scan in ⌘P, for something one click away on the Card itself.
- **Reusing the open Card always, by `{"from":"command"}`**: a command line's message isn't a Card's input, and some Plugins want a Card per use.
- **A generic `{"from":"input"}` again for a reused Card**: a Backend reads its input once, before the Workspace; an Action's input comes later and means "show this now".

## Consequences

- Using an Action gives the Plugin, and its Backend, what the Card shows: a Viewer's file path. Only using it does: a Plugin doesn't hear which files you open.
- More kinds of Card (`terminal`, with its Working directory; other Plugins' Cards) and more `when` (a file's extension, a Change) can be added to the interface without changing what a Plugin has declared.
- The page reads the Actions when the window starts and whenever it comes forward, so one installed while yap runs shows from then on.
