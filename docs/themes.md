# Themes

A Theme is one set of colours, made for light or for dark. yap comes with **Aura Dark**, the default, and **Aura Light**: Aura's accents on a light background, with every text colour at least 4.5 to 1 against what it's drawn on (WCAG AA). You can write your own.

## Choosing one

The `theme` Setting, in your [settings file](settings.md) or a [Workspace file](workspace-file.md), is a Theme's name:

```jsonc
"theme": "Aura Light"
```

or a Theme for each mode, with `mode` saying which to use: `"light"`, `"dark"`, or `"system"` to follow the system's light or dark mode as it changes, on macOS and Linux:

```jsonc
"theme": { "mode": "system", "light": "Aura Light", "dark": "Aura Dark" }
```

`mode` defaults to `"system"`, `light` to `"Aura Light"` and `dark` to `"Aura Dark"`. A name that no Theme has falls back to Aura's Theme of the slot's kind: Aura Light for `light`, Aura Dark for `dark` and for a single name, and yap says so in the window. The window's own title bar, scrollbars and menus follow the Theme's kind; when windows wear different Themes, they follow the window you use.

## Your own Themes

Put theme files in `~/.config/yap/themes/` (`$XDG_CONFIG_HOME/yap/themes/` on Linux, when that names an absolute path; `yap-dev/themes/` for a debug build; next to the file `YAP_SETTINGS` names). yap reads every `*.json` file there, with comments and trailing commas allowed, and follows them as you save: every window repaints at once.

```jsonc
// ~/.config/yap/themes/paper.json
{
  "themes": [
    {
      "name": "Paper",
      "appearance": "light",
      "colors": {
        "background": "#fdfdf6",
        "accent": "#7b3fa0",
        "terminal": { "red": "#c0392b" }
      }
    }
  ]
}
```

- A file holds one or more Themes.
- `appearance` is `"light"` or `"dark"`: it sets the window's `color-scheme` and native theme.
- A Theme names only the colours it changes. The rest come from Aura Light, or Aura Dark for a dark Theme, so a Theme keeps working when yap adds a colour.
- Colours are `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`. `terminal` and `syntax` are groups, written nested as above.
- When two Themes share a name, yours wins over the built-in one, and a later file (by name) over an earlier one.
- A colour that's misspelled or isn't a colour is ignored, and yap says so in the window. A file that isn't valid JSON keeps its last good version, and yap says why.
- yap makes the `themes` folder when it starts; it follows a folder that was there at launch.

## The colours

Each is a name in `colors`. The window's translucent colours (the faint buttons, the hovers, the shadows) are a Theme colour mixed with transparency, so a Theme sets one colour for each.

### The window

| Colour | What it colours | Aura Dark | Aura Light |
|---|---|---|---|
| `background` | Cards, and the code and Markdown they show | `#15141b` | `#fbfaff` |
| `canvas` | Behind the Cards: the window itself | `#0d0c12` | `#ece9f5` |
| `panel` | The ⌘P palette; table headers and hunk headers in Markdown and diffs | `#1c1b22` | `#f3f1fa` |
| `raised` | Things that float over a Card: menus, notices, the find bar; inline code | `#211f2a` | `#ffffff` |
| `border` | Lines inside a Card: dividers, the line-number gutter, table borders | `#29263c` | `#dcd8ea` |
| `cardBorder` | The outline of a Card, and the handles between Cards | `#26233a` | `#d6d2e6` |
| `text` | Text | `#edecee` | `#1d1b26` |
| `textDim` | Secondary text: titles, tabs that aren't selected, hints | `#a9a7b0` | `#55526b` |
| `textMuted` | Quiet text: file paths, captions | `#6d6d6d` | `#656279` |
| `textFaint` | Line numbers | `#4a4855` | `#8a879c` |
| `prose` | The body text of a rendered Markdown file | `#dcdbe0` | `#2b2937` |
| `onAccent` | Text on a filled `accent`, `highlight`, `success` or `warning` | `#15141b` | `#ffffff` |
| `accent` | yap's own colour: the Card in use, the handles you drag, the outline of the ⌘P palette | `#a277ff` | `#6a3fd6` |
| `highlight` | What's selected or yours: the selected tab and view, a Prompt bar that replies, Badges | `#f694ff` | `#a31fbd` |
| `success` | Good news: an Agent that's done, added lines | `#61ffca` | `#07795a` |
| `warning` | Needs a look: an Agent that's blocked, notices, the match you're at when finding | `#ffca85` | `#8f5200` |
| `info` | Links and references | `#82e2ff` | `#0a6a94` |
| `error` | Bad news: an Agent that failed, removed lines | `#ff6767` | `#c0272d` |
| `wash` | A faint layer over a surface: buttons, chips and hovers. yap mixes it with transparency, so pick the colour that stands out against `background`: white for a dark Theme, ink for a light one. It may have an alpha. | `#ffffff` | `#1b1530` |
| `shadow` | The shadows under floating things, and what darkens a pressed button. It may have an alpha, which lightens every shadow. | `#000000` | `#1b153066` |
| `tooltip` | The background of a hint that floats over a Card | `#000000` | `#1d1b26` |
| `onTooltip` | Text on a `tooltip` | `#edecee` | `#f4f3f9` |
| `findMatch` | The other matches while finding in a Card | `#5c4a2e` | `#ffe0a8` |
| `checkerA` | One of the two squares behind a picture with a transparent background | `#222029` | `#e6e3ef` |
| `checkerB` | The other | `#1a1920` | `#f6f5fb` |
| `paper` | Behind an HTML file shown in a Card: web pages expect white | `#ffffff` | `#ffffff` |

### The Terminal

Written nested: `"terminal": { "red": "#c0392b" }` is `terminal.red`.

| Colour | What it colours | Aura Dark | Aura Light |
|---|---|---|---|
| `terminal.foreground` | Text | `#cdccce` | `#2b2937` |
| `terminal.background` | Background | `#15141b` | `#fbfaff` |
| `terminal.cursor` | The cursor | `#adacae` | `#6a3fd6` |
| `terminal.cursorAccent` | The character under a block cursor | `#2d2d2d` | `#fbfaff` |
| `terminal.selection` | Selected text. It should have an alpha, so the text shows through. | `#3d375e7f` | `#6a3fd633` |
| `terminal.black` | ANSI colour 0 | `#15141b` | `#1d1b26` |
| `terminal.red` | ANSI colour 1 | `#ff6767` | `#c0272d` |
| `terminal.green` | ANSI colour 2 | `#61ffca` | `#07795a` |
| `terminal.yellow` | ANSI colour 3 | `#ffca85` | `#8f5200` |
| `terminal.blue` | ANSI colour 4 | `#a277ff` | `#5a37c8` |
| `terminal.magenta` | ANSI colour 5 | `#61ffca` | `#a31fbd` |
| `terminal.cyan` | ANSI colour 6 | `#a277ff` | `#0a6a94` |
| `terminal.white` | ANSI colour 7 | `#cdccce` | `#656279` |
| `terminal.brightBlack` | ANSI colour 8 | `#2d2d2d` | `#55526b` |
| `terminal.brightRed` | ANSI colour 9 | `#ffca85` | `#a02028` |
| `terminal.brightGreen` | ANSI colour 10 | `#a277ff` | `#056a4c` |
| `terminal.brightYellow` | ANSI colour 11 | `#ffca85` | `#7a4600` |
| `terminal.brightBlue` | ANSI colour 12 | `#a277ff` | `#4a2bb0` |
| `terminal.brightMagenta` | ANSI colour 13 | `#61ffca` | `#8a1aa3` |
| `terminal.brightCyan` | ANSI colour 14 | `#61ffca` | `#085a7d` |
| `terminal.brightWhite` | ANSI colour 15 | `#edecee` | `#3d3a52` |

### Syntax

The colours of source files in a Viewer. Written nested: `"syntax": { "keyword": "#6a3fd6" }` is `syntax.keyword`.

| Colour | What it colours | Aura Dark | Aura Light |
|---|---|---|---|
| `syntax.keyword` | Keywords, and `true`, `false` and `null` | `#a277ff` | `#6a3fd6` |
| `syntax.string` | Strings | `#61ffca` | `#07795a` |
| `syntax.comment` | Comments | `#6d6d6d` | `#656279` |
| `syntax.number` | Numbers | `#ffca85` | `#8f5200` |
| `syntax.type` | Types, JSON keys, tags in HTML, links in Markdown | `#82e2ff` | `#0a6a94` |
| `syntax.attribute` | Attributes and properties in HTML and CSS, list markers in Markdown | `#ffca85` | `#8f5200` |
| `syntax.heading` | Headings in Markdown | `#a277ff` | `#6a3fd6` |
| `syntax.meta` | Attributes such as `#[derive]`, decorators and table rows | `#f694ff` | `#a31fbd` |

## For Plugins

yap sets every colour as a CSS variable on the page's root, with `color-scheme`, and sets them again when the Theme changes (ADR 0009). The name is `--yap-` and the colour's name in kebab case: `cardBorder` is `--yap-card-border`, `terminal.brightRed` is `--yap-terminal-bright-red`, `syntax.keyword` is `--yap-syntax-keyword`.

```css
.card { background: var(--yap-background); color: var(--yap-text); border: 1px solid var(--yap-card-border); }
```
