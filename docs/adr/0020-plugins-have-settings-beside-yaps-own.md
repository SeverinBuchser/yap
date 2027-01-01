# Plugins have settings, beside yap's own

A Plugin can have something you choose once and keep in every Workspace, as you keep a Theme: the issues Plugin (ADR 0022) lets you say whether a self-hosted server is GitHub or GitLab. So a Plugin declares **settings**. They live among yap's own Settings, in the same files and in the same Settings Card, and nothing sets them apart as a Plugin's but their key. yap owns them as it owns its own: it stores them, checks them and draws them. A Plugin only reads its own.

```jsonc
// ~/.config/yap/settings.json
{
  "font": { "size": 14 },
  "theme": "Aura Dark",
  "issues": { "forges": { "git.acme.dev": "gitlab" } }
}
```

## Declared in `plugin.json`

As with Actions (ADR 0017), a Plugin's settings are data in its `plugin.json`, so yap can show them while none of the Plugin's Cards is open:

```json
"settings": {
  "forges": {
    "type": { "map": { "enum": ["github", "gitlab"] } },
    "default": {},
    "title": "Forges",
    "description": "Whether a host is GitHub or GitLab, when gh and glab don't say."
  }
}
```

- **The key** is the setting's name, under the Plugin's name in the file: `issues.forges`.
- **`type`**: `"boolean"`, `"number"`, `"string"`, `{ "enum": [...] }`, or `{ "map": <one of those> }`, a map from any string to values of that type. The Settings Card has a control for each, and a map is a list of rows, each a key and a value, that you can add to and remove from.
- **`default`**: the value while you haven't set one. It must be of the type.
- **`title`** and **`description`**: what the Settings Card shows.
- **`scope`**: `"you"` for a setting only your settings file may set, as `checkForUpdates` is. Without it, a Workspace file can set it too.

yap checks the declaration when it reads `plugin.json`. A setting's key is made of letters, digits, `-` and `_`, and its `title` and `description` are required. A type it doesn't know, an `enum` with no values, a default that doesn't fit its type, or a field it doesn't know makes the Plugin one that can't be opened, which `yap plugin list` says.

## Alongside yap's own

- **The files.** Each Plugin's settings are one object at the top level of your settings file, under the Plugin's name. A Workspace file overrides them as it overrides yap's own, setting by setting: plainly in a `.yap-workspace`, and under `yap.` in a `.code-workspace` (`"yap.issues": {…}`). A map is one setting, so a Workspace's `forges` replaces yours whole.
- **The Settings Card.** A Plugin's settings are in the same list as yap's own, in both scopes, with the same controls, the same reset button and the same filter. A setting whose Plugin isn't installed isn't shown; its key stays in the file, as any key yap doesn't know does.
- **One writer.** The Settings Card and the File menu write the files, as before, and nothing else does.
- **Bad values** are treated as yap's own are: yap ignores one, uses the default, and the Settings Card shows what's wrong next to the key.
- **Names.** Plugins and yap's own Settings now share the files' top-level keys. So a Plugin can't take the name of any of them: `font`, `zoom`, `defaultAgent`, `theme`, `checkForUpdates`, and the Workspace file's `folders`, `environment` and `ignore`. `yap plugin install` refuses such a name, as it refuses a Built-in Plugin's. When a later yap adds a Setting whose key an installed Plugin already has, yap's Setting wins, and `yap plugin list` says that Plugin's settings are ignored.

## Reading them

A Backend reads `{"from":"settings","message":{…}}` after its `workspace` line, and again whenever a value changes: every setting the Plugin declared, resolved as the window sees it, the Workspace file over your file over the defaults. A Frontend gets the same values in a `settings(values)` handler registered with `yap.register`, before `open` and again on every change, so a Plugin with no Backend can use its settings too. A Plugin hears only its own settings. A Plugin that declares none gets no `settings` line and no call of its handler.

## Considered Options

- **A Plugin writing its own settings**, with a `{"to":"settings"}` line: one click to keep a choice made in its Card, but a second writer of your files, beside the Settings Card. A Plugin that wants a choice kept can say which setting holds it, and you set it where every other Setting is set.
- **A section of their own**, `"plugins": { "issues": {…} }` in the file and a Plugins part of the Settings Card: keeps Plugins' names apart from yap's keys, but sets Plugins' settings apart from the ones you look for them beside.
- **A file per Plugin** in yap's own folder, beside the installed Plugin: removed with the Plugin, but not in the file you edit and back up, and a Workspace file couldn't override it.
- **Free-form JSON a Plugin keeps for itself**, undeclared: no schema to write, but the Settings Card could show it only as raw JSON, and nothing checks a value.
- **Settings kept in a Card's input**, saved with the Layout: needs nothing new, but a second Card, or a closed one, forgets what you chose.

## Consequences

- Plugin names and yap's own Setting keys share one namespace, and a new Setting of yap's can take a key a Plugin has. The Settings Card and `yap plugin list` say when it does.
- The Settings Card draws controls from declarations, a Plugin's as well as yap's own, and gains a control for maps.
- A Built-in Plugin's settings are documented in `docs/settings.md` with yap's own. Other Plugins document theirs.
- The interface stays version 1: a Plugin that declares no settings, and a Backend that ignores the `settings` line, work as before.
