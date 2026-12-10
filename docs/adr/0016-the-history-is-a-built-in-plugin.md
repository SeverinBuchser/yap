# The History is a Built-in Plugin

ADR 0009 says "in the end yap's own Cards become Plugins too", and ADR 0014 started with the Docker container list. The History is the first of yap's own Cards to become one: the Built-in Plugin `history`, in `plugins/history/`, with its Backend `yap backend history`.

The History did things a sandboxed Plugin couldn't: it had yap's prompt bar under it and added commits to it as References, an Agent waited on it for your Reply, it opened files in Viewers, it switched between the Workspace's checkouts, and its diffs had syntax colours. So the interface grows, for every Plugin, not only Built-in ones:

- **A prompt bar.** `"promptBar": true` in `plugin.json` puts yap's prompt bar under the Card. The Frontend adds References to it with `yap.reference({ chip, say, reply, file })`: the chip the bar shows, what a Prompt says, what a Reply carries (`commit`, `path`, `lines`, `quote`), and the Workspace file it's about, whose path as the Agent can open it takes the place of `{path}` in `say` and is the Reply's `path`. You still see every chip, and send the Prompt yourself.
- **A Reply.** While `yap plugin open … --wait` waits on a Card with a prompt bar, its bar is a reply bar, with `--message`, as a Viewer's is for `yap open --wait`. Your Reply (text and the References added meanwhile, or Done) is what the command prints, and the Card stays open. The Plugin can still respond itself; whichever comes first ends the wait.
- **Opening a file.** `yap.openFile({ root, path })` opens a file of the Workspace in a new Viewer. yap's page takes only a root that is one of the Workspace's Places, and the core resolves the file, so a Plugin can't open what lies outside the Workspace. Nothing of the file comes back to the Plugin.
- **Syntax colours.** `yap.highlight(text, path)` gives the text as HTML with yap's own highlighting, for the language `path`'s extension names, in the Theme's `syntax` colours. It's yap's highlighter, `ui/js/highlight.js`, which the core puts into every Plugin's page beside yap's script, allowed by its hash like it. It runs inside the sandbox and reads nothing.
- **The top bar.** `yap.setHead(items)` puts items in the Card's top bar, the one every Card has: step buttons, buttons, a menu, a switch, what the Card is narrowed to, a note and spacers. yap draws them with its own controls, so the History looks as it did when it was yap's own, and tells the Plugin which you used. Items are data, not HTML: a Plugin can't draw outside its frame.
- **Closing.** `yap.close()` closes the Card as its ✕ does, so a Plugin can close on Esc.
- **The Workspace, for a Backend.** A Backend reads `{"from":"workspace","message":{root, places}}` after its input, before anything from its Card, and again whenever the Workspace of its Card's window changes: each Place with its root, name, Badges, and whether it's in git or a Worktree. A Backend could find out all of it anyway; this tells it what the window shows.

On the command line, `yap history` goes, and `yap plugin open` gains `--input <json>`, so no file is needed for an input:

```sh
yap plugin open history --input '{"path":"/abs/src/auth.rs","commit":"3f2a9c1"}' --wait --message 'Ready to push?'
```

The CLI resolves and checks nothing in the input: yap passes it on, as it does every Plugin's. The History's Backend reads it against the Workspace: `root` must be one of its checkouts, a relative `path` is in that checkout (or the Workspace root), and the Card says what's wrong, such as a commit that doesn't exist. The Backend reads git only in the checkouts the `workspace` line names, whatever its Card asks. `yap plugin send history '{"show":{…}}'` shows something else in the open History, and so do yap's own History buttons.

## Considered Options

- **Calls only Built-in Plugins get**: they ship with yap and could be trusted with more. But every new Card yap moves into a Plugin would widen that gap, and a Plugin you install couldn't do what the History does. Nothing here lets a Plugin read anything: References are text you see and send yourself, and a file opens where you see it.
- **Dropping the prompt bar and References from the History**: simpler, but Agents ask "Ready to push?" on a commit, and you answer by pointing at commits.
- **Keeping `yap history` as a short form of `yap plugin open history`**: Agents' commands would stay as they were, but the CLI would know one Plugin's input, which ADR 0009 keeps it from.
- **The History drawing its own reply box and calling `yap.respond`**: a second reply bar, unlike the Viewer's, and its References wouldn't reach Prompts.
- **A toolbar inside the Plugin's frame**: needs nothing new, but a Card would have two bars, and the Plugin's would look like yap's only as long as it copied yap's styles.
- **Letting a Plugin carry more script files, such as a highlighter of its own**: a change to the Plugin format for one library; yap's highlighter already matches what Viewers show.
- **The Workspace's checkouts in the History's input**: a command line doesn't know them, and the input of a Card that comes back with the Layout would be stale.

## Consequences

- A Plugin's References go into Prompts you send to Agents. A Plugin can phrase them as it likes, so a hostile one could try to steer an Agent; you see each chip before you send it.
- The History is opened from the Search and ⌘P under its own name, from a Viewer's and a Terminal's History button, and with `yap plugin open history`. Its Card comes back with the Layout, with the input it was opened with. A History saved before it was a Plugin comes back as one.
- The History reads git in a process of its own: a git that hangs no longer holds a thread of yap's.
- `yap history` is gone, and the yap skill tells Agents to use `yap plugin open history`.
- `ui/js/highlight.js` is shared by yap's page and every Plugin's, so it stays one standalone file with no imports.
