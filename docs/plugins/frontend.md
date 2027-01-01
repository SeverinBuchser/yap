# The Frontend

A Plugin's Frontend is made of `index.html` and `plugin.js`. yap builds a web page of them, runs it in a sandboxed `iframe` inside the Card and puts a frozen `yap` object in it, the **interface**. This page documents interface version `1`. [`yap.d.ts`](yap.d.ts) declares the same in TypeScript.

- [The page](#the-page)
- [`yap.register`](#yapregisterhandlers): what yap calls
- [Calls](#calls): `setTitle`, `setHead`, `send`, `respond`, `close`, `openFile`, `reference`, `highlight`, `markdown`
- [The top bar](#the-top-bar)
- [References](#references)
- [Colours](#colours)
- [Keys and Focus](#keys-and-focus)
- [Limits](#limits)

## The page

yap builds the page from the Plugin's two files:

1. yap's own `<meta>` policy and script come first, so the `yap` object exists before any of the Plugin's code runs.
2. The markup and styles of `index.html` follow. yap supplies the doctype, so the page is never in quirks mode. A `<script>` written into `index.html` doesn't run.
3. `plugin.js` follows as a classic script, the last thing in `<body>`, so the markup is in the page when it runs. It isn't a module and can't `import`.

The page can't load anything: no `fetch`, WebSockets, stylesheets, scripts, frames or `import()`. Images and fonts may be `data:` URLs, and styles may be inline or in `<style>`. The Frontend has no storage that lasts. Anything a Plugin needs from outside the page comes from its input, its messages or its [Backend](backend.md).

## `yap.register(handlers)`

Says what yap may call. Call it once, at the top level of `plugin.js`. A second call throws. What yap sent before `register` waits and is delivered right after it.

```js
yap.register({
  open(input) {},        // required in practice: draw the Card for this input
  receive(message) {},   // a message from the command, or from the Backend
  find() {},             // optional: ⌘F in the Card
  head(id, value) {},    // optional: an item of the top bar was used
  settings(values) {},   // optional: the Plugin's settings
});
```

Every handler is optional. An exception thrown in one is logged to the page's console as `yap: the Plugin failed: …`, and the Card carries on.

### `settings(values)`

The [settings](manifest.md#settings) the Plugin declares, every one by its key, as they apply in the window: the Workspace file over your settings file over the defaults. yap calls it before `open`, and again whenever one of them changes. A Plugin that declares none isn't called. A Plugin hears only its own.

```js
let forges = {};
yap.register({
  settings(values) { forges = values.forges; },
  open(input) {},
});
```

### `open(input)`

yap calls it with the Card's input: the JSON that `yap plugin open --input` or `<file>` gave, or an Action's `input`. A Card opened from the Search or ⌘P gets `null`, so handle `null`.

`open` comes first, after `settings`, once the page has loaded. A Plugin without a Backend gets `open` again when an Action with `"reuse": true` reuses its open Card, so draw from scratch each time. A Card that comes back with the Layout, which only a Plugin with a Backend does, gets the input it was first opened with.

### `receive(message)`

A message for the Frontend:

- **Without a Backend**, it's from the command line: each JSON line on the stdin of `yap plugin open … --wait --messages`, and each `yap plugin send <name or Card id> <message>`.
- **With a Backend**, it's what the Backend wrote as `{"to":"card","message":…}`. The Backend is the only sender. Commands reach it, not the Frontend.

### `find()`

Called when you press ⌘F (Ctrl+Shift+F on Linux) with the Card in Focus. Without `find`, ⌘F does nothing in the Card. Focus your own search field, or the first match.

### `head(id, value)`

Called when you use an item of the Card's top bar that has an `id`. `value` is the chosen option's `value` for a `pick` or a `switch`, and `null` for the rest. See [the top bar](#the-top-bar).

## Calls

Every call but `highlight` and `markdown` returns nothing and doesn't wait. Everything yap receives is checked, and a value that isn't what yap expects is dropped, cut or ignored.

Inputs, messages and responses are JSON. yap sends what you pass through `JSON.parse(JSON.stringify(value))`, so `undefined` becomes `null`, a `Date` a string, and functions disappear.

### `yap.setTitle(text)`

Names the Card's tab. `text` is made a string.

### `yap.setHead(items)`

Puts `items` in the Card's top bar, replacing what was there. See [the top bar](#the-top-bar).

### `yap.send(message)`

Sends a message on:

- **Without a Backend**, to the command waiting on the Card. A command run with `--messages` prints it as `{"message":…}`, and one without prints nothing for it. With no command waiting, it's dropped.
- **With a Backend**, to the Backend, as `{"from":"card","message":…}`.

### `yap.respond(response)`

Ends the Card with a response, and yap closes the Card:

- **Without a Backend**, the command waiting with `--wait` prints `response` and exits 0. With no command waiting, the Card just closes.
- **With a Backend**, the Backend reads `{"from":"respond","message":…}`, then `{"from":"closed"}`. The waiting command prints only what the Backend writes as `{"to":"respond",…}` before it exits. A Backend that writes nothing leaves the command printing `Closed: …` ([Answering the command](backend.md#answering-the-command)).

### `yap.close()`

Closes the Card as its ✕ does, with no response. A waiting command prints `Closed: …` and exits 0.

### `yap.openFile({ root, path })`

Opens a file of the Workspace to look at it: where a Viewer shows it already, else in the Loose Viewer, which the next file opened this way replaces until you keep it. It never covers the Plugin's Card ([ADR 0018](../adr/0018-new-cards-open-in-a-home.md)). `root` is the root of one of the Workspace's Places, as a Backend hears in its [`workspace` line](backend.md#the-workspace-line). `path` is the file's path inside that Place. A root that isn't a Place, or a file outside it, opens nothing. Nothing of the file comes back to the Plugin.

### `yap.reference({ chip, say, reply, file })`

Adds a Reference to the prompt bar's next Prompt or Reply. It works only in a Card whose Plugin has `"promptBar": true`. See [References](#references).

### `yap.highlight(text, path) → string`

Returns `text` as HTML, coloured as yap's Viewers colour it. It picks the language from `path`'s extension (`.rs`, `.js`, `.json`, `.md`, …), and wraps each token in `<span class="t-…">`, which yap's styles colour with the Theme's `syntax` colours. For a language yap doesn't know, it returns the text escaped. Set the result as `innerHTML`:

```js
pre.innerHTML = yap.highlight(source, "src/main.rs");
```

### `yap.markdown(text) → string`

`text`, which is Markdown, as HTML, rendered as a Viewer's rendered mode renders a Markdown file: headings, lists and task lists, tables, fenced code, quotes, rules, links, images, bold, italics and strikethrough. Set the result as `innerHTML`:

```js
body.innerHTML = yap.markdown("## Steps\n\n- Open the app\n\n![the error](shot.png)");
```

It's safe to set: everything in `text` is escaped, so HTML in it shows as text, and the result holds no script, handler or style of its own. What differs from a Viewer:

- **Code blocks** are coloured as `yap.highlight` colours them, for the language after the fence.
- **Images** can't be loaded, so each is `<span class="md-image">Image: …</span>`, naming its alt text, or else its file.
- **Links** are `<a data-href="…" title="…">`, with no `href`, so they go nowhere. Style them as you like.

yap adds no other styles: style the elements as your Card needs.

## The top bar

A Card's top bar shows the Plugin's icon and name, then the items of `setHead`, then yap's own buttons. yap draws the items with its own controls, so they look like the rest of yap and can hold only text. Each `setHead` replaces the items before it.

```js
yap.setHead([
  { kind: "nav", id: "back", label: "‹", disabled: history.length === 0 },
  { kind: "switch", id: "view", value: "list", options: [{ value: "list", label: "List" }, { value: "grid", label: "Grid" }] },
  { kind: "pick", id: "branch", value: "main", options: branches.map((b) => ({ value: b, label: b })) },
  { kind: "filter", id: "query", label: "“login”", clear: "Show everything" },
  { kind: "spacer" },
  { kind: "note", label: "12 items" },
  { kind: "button", id: "refresh", label: "Refresh", title: "Ask again" },
]);
```

| `kind` | What yap draws | Fields | Using it calls |
|---|---|---|---|
| `nav` | A step button, such as `‹`, in front of the icon | `id`, `label`, `disabled` | `head(id, null)` |
| `button` | A button | `id`, `label`, `disabled` | `head(id, null)` |
| `pick` | A menu of `options`, showing the one whose `value` is `value`. Hidden with fewer than two options | `id`, `options`, `value` | `head(id, value)` |
| `switch` | A row of buttons, of which the one whose `value` is `value` is on | `id`, `options`, `value` | `head(id, value)` |
| `filter` | What the Card is narrowed to, with a ✕ whose tooltip is `clear` | `id`, `label`, `clear` | `head(id, null)`, from the ✕ |
| `note` | Muted text, which is dropped first when the Card is narrow | `label` | nothing |
| `spacer` | Space that pushes the items after it to the right | none | nothing |

Every item may also have a `title`, its tooltip. An option is `{ value, label }`. Its `value` must be a string, and its `label` defaults to the `value`.

yap keeps the first 30 items and the first 100 options of each. It cuts `id`, `label`, `clear` and option labels to 80 characters, and `value` and `title` to 2000. It drops an item of a kind it doesn't know.

## References

A Plugin with `"promptBar": true` in its [`plugin.json`](manifest.md) gets yap's prompt bar under its Card. The bar sends Prompts to a Terminal, and while a command waits on the Card with `--wait`, it's a reply bar that answers that command ([ADR 0016](../adr/0016-the-history-is-a-built-in-plugin.md)). `yap.reference` adds what the Plugin shows to the next Prompt or Reply, as selecting lines does in a Viewer.

```js
yap.reference({
  chip: "3f2a9c1 Fix login",                             // what the bar shows, up to 80 characters
  say: "commit 3f2a9c1 (Fix login) in {path}",           // what a Prompt says
  reply: { commit: "3f2a9c1" },                          // what a Reply carries
  file: { root: place.root, path: "src/auth.rs" },       // optional: the file it's about
});
```

| Field | What it is |
|---|---|
| `chip` | Required. The chip the prompt bar shows, up to 80 characters. |
| `say` | Required. The text a Prompt carries for it, up to 2000 characters. |
| `reply` | What a Reply carries for it: an object with any of `commit`, `path`, `lines` and `quote`, each a string, and `data`, [the Plugin's own](#a-plugins-own-data). Other keys are dropped. |
| `file` | `{ root, path }`, a file of the Workspace the Reference is about. With it, `{path}` in `say` becomes the file's path as the Agent can open it, and the Reply's `path` is that path. A `root` that isn't a Place, or a `path` with `..`, drops the Reference. |

A Reply ends the waiting command, which prints `{"kind":"reply","text":…,"references":[…]}`, or `{"kind":"done"}`, as `yap open --wait` prints it. The Card stays open. Without a prompt bar, `reference` does nothing.

### A Plugin's own data

`reply.data` is any JSON, for what yap has no kind for. yap passes it on unread, and the waiting command gets it in the Reply's `references` with the Plugin's name, which yap adds:

```js
yap.reference({
  chip: "#12 Login fails",
  say: 'GitHub issue #12 in owner/repo: "Login fails"',
  reply: { data: { repo: "owner/repo", number: 12 } },
});
```

```json
{"kind":"reply","text":"this one","references":[{"plugin":"issues","data":{"repo":"owner/repo","number":12}}]}
```

`commit`, `path`, `lines` and `quote` may sit beside `data`. A Prompt carries only `say`.

## Colours

yap sets its Theme's colours as `--yap-*` CSS variables on the page's root, and its `color-scheme`, and updates them when the Theme changes. Use them, and the Card follows light and dark like yap's own Cards. A colour's name in kebab case, after `--yap-`, is its variable: `cardBorder` is `--yap-card-border`, and `syntax.keyword` is `--yap-syntax-keyword`.

```css
body { background: var(--yap-background); color: var(--yap-text); }
.muted { color: var(--yap-text-muted); }
.row { border-bottom: 1px solid var(--yap-border); }
.row:hover { background: var(--yap-raised); }
a, .accent { color: var(--yap-accent); }
.ok { color: var(--yap-success); } .bad { color: var(--yap-error); }
```

The ones a Card uses most: `background`, `raised`, `border`, `text`, `textMuted`, `textFaint`, `accent`, `highlight`, `success`, `warning`, `info` and `error`. [The guide to Themes](../themes.md) lists them all.

## Keys and Focus

Keys you type stay in the Plugin's page. yap's ⌘ shortcuts (Ctrl+Shift on Linux) still work while the Card has Focus, except the ones that edit text: select all, copy, cut, paste, undo and redo stay in the page. ⌘F calls [`find()`](#find).

Clicking in the page, or moving keyboard focus into it, makes the Card the one used last, as clicking one of yap's own Cards does. When yap gives the Card Focus, for example with ⌘1, it gives the page's window keyboard focus. Put keyboard focus where typing should go in `open`.

## Limits

| What | Limit |
|---|---|
| One input, message or response | About 1 MB of JSON, as the command line sends it |
| Items in the top bar | 30, with 100 options each |
| A Reference's chip | 80 characters |
| A Reference's `data` | About 1 MB of JSON, as a message; a larger one drops the Reference |
| Network, storage, frames, WebRTC | None (see [What a Plugin can't do](../plugins.md#what-a-plugin-cant-do)) |
