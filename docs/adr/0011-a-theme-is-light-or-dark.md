# A Theme is light or dark, and the Settings pair them

A Theme is one set of colours, made for light or for dark. A theme file holds one or more Themes: the built-in one holds Aura Dark and Aura Light. The Setting `theme` names one Theme (`"Aura Dark"`, the default), or one for each mode and when to use which: `{ "mode": "system", "light": "Aura Light", "dark": "Aura Dark" }`, with `mode` `light`, `dark` or `system`. Your own theme files go in `~/.config/yap/themes/`. A Theme names only the colours it changes; the rest come from Aura's Theme of the same kind. This is how Zed and Ghostty do it.

## Considered Options

- **One Theme with a light and a dark version, picked by an Appearance Setting**: one file per look, but pairing a dark Theme with someone else's light one needs a new file that combines them, a light-only Theme needs a rule of its own, and it's two Settings and two terms instead of one.
- **Only built-in Themes**: less to document, but no way to make yap yours.
- **Every colour required in a Theme**: simpler to read, but a Theme that changes the accent would copy some 40 colours, and break when yap adds one.

## Consequences

- yap knows whether a Theme is light or dark, and sets the window's and the Plugins' `color-scheme` from it.
- The theme file's format is public: renaming a colour breaks Themes people have written. `docs/themes.md` lists every colour.
- Every colour yap draws must come from the Theme: none hard-coded in `ui/style.css` or `ui/js/`.
- A Workspace file can set `theme`, like any Setting, so windows (#20) can look different.
