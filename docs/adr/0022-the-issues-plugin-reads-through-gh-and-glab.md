# The issues Plugin reads through gh and glab

Agents already read and write a repository's issues with `gh` and `glab`. What they can't do is show you the issues, take the one you point at into a Prompt, or wait for the one you pick. So yap gets a Built-in Plugin, `issues` (ADR 0014), whose Card shows the **Issues** of one repository of the Workspace at a time, on its **Forge**, GitHub or GitLab. The Card only reads: you browse, you add an Issue to a Prompt as a Reference, and an Agent waiting on the Card gets back the Issue you pick. The `prototype/issues-card` branch holds the prototype this was decided on.

Each part does one job:

```
yap           Settings, Terminals, the prompt bar, Markdown: knows nothing of Issues
  ─── the Plugin interface ───
Backend       the Issues: which repositories, their state, each Issue, its Reference and its Pick
  └ Forge     the one place GitHub and GitLab differ: an adapter for gh, one for glab
  ─── messages ───
Frontend      draws what the Backend sends, and sends back what you did
```

## The Backend owns the Issues

`yap backend issues` is the only part that knows what an Issue is. It reads the Workspace's Places (ADR 0016), asks each one in git which repository it belongs to, and drops repeats, so a Worktree and its main checkout are one repository. For the repository shown, it keeps one state: **ready**, **missing** (the Forge's CLI isn't installed), **signed out** (the CLI has no account for the host), or **unknown host** (neither CLI knows it).

It sends the Frontend each Issue ready to draw: its number, title, state, labels, assignee, comment count, its URL, and its Reference already made. It asks the Forge when the Card opens, when you use Refresh, and when a sign-in ends. It doesn't poll: a Forge's API is rationed per hour, and Issues don't change by the second. An Issue's body and comments are asked for when you open it.

**Which Forge a host is.** The `issues.forges` setting says, where it names the host (ADR 0020). Otherwise `github.com` is GitHub and `gitlab.com` is GitLab, and any other host is the Forge whose CLI is signed in to it: `gh auth status` and `glab auth status` list their hosts. The CLIs already know which is which, so yap keeps no copy. For a host neither knows, the Card offers Sign in with gh and Sign in with glab: the one you sign in with is your choice, and the CLI keeps it. The setting is for the rare host that needs to be forced, and you set it in the Settings Card, as every setting.

## The Forge is the one seam between GitHub and GitLab

Inside the Backend, everything that differs between GitHub and GitLab sits behind one interface, with two adapters: one runs `gh`, one runs `glab`.

- **status(host)**: installed, signed in to the host, or not.
- **repository(place)**: the repository a checkout's remote names, if it's on this Forge.
- **issues(repository, filter)** and **issue(repository, number)**: from the CLI's JSON (`--json`, `--output json`), in the Backend's one shape of an Issue.
- **browse(repository, number)**: the command line that opens it in the browser (`gh issue view --web`, `glab issue view --web`).
- **sign in(host)** and **install()**: the command lines for a Terminal (below).

The rest of the Backend never names `gh` or `glab`. A third Forge is a third adapter, and the Backend's tests run against a fake one.

## The Frontend only draws

The Frontend draws the state, the list and the open Issue, and sends the Backend what you did: show this repository, Open or Closed, this label, open #12, Pick #12, Reference #12 (which it passes to `yap.reference` as the Backend made it), open in browser, sign in, install, refresh. It builds no text, URL or answer of its own.

- **Drill in.** The list fills the Card: each Issue with its number, title, labels, assignee and comment count. Opening one replaces the list with the Issue, its body and its comments. ‹ in the top bar, or Esc, goes back to the list, where you were. One layout at every width: a Card beside a Terminal is often narrow.
- **The top bar**: ‹ while an Issue is open, the repository menu (as the History picks a checkout), Open or Closed, the label the list is narrowed to (clicking a label narrows it, ✕ widens it again), the count, and Refresh.
- **Read only.** Each Issue has Reference, Open in browser and Copy link. Commenting, labelling and closing are for the Agent, which has the CLI, or for later (IDEAS.md).
- **Bodies are Markdown**, drawn with `yap.markdown(text)` (below). The page can't load images (ADR 0009), so each is a placeholder that names it, and Open in browser shows it.

### Its Find stays out of yap's Search

The Card has a field that narrows its list by title or number. It is **Find** in one Card, as the glossary has it, not a second **Search**:

- ⌘F (Ctrl+Shift+F on Linux) in the Card calls its `find()`, which puts the cursor in the field. It narrows only this Card's list, in the page, and never opens a Card.
- yap's own keys stay yap's while the field has the cursor: ⌘P opens ⌘P, ⇧⌘F the Find Card, as in any Plugin's page. The Card catches no key of yap's, and the field is labelled "Find", not "Search".
- Issues are not in the Search Card or ⌘P. Those list files, views and Plugins, and the `issues` Plugin shows there once, by its name, as the Docker Card does. Typing `#12` into ⌘P looks for a file, as it always has.

## yap stays out of Issues

What the Plugin needs from yap, yap offers every Plugin, and none of it knows what an Issue is:

- **`yap.markdown(text) → html`**, beside `yap.highlight`: yap's own Markdown rendering, as Viewers show it, safe to put in the page, with the Theme's syntax colours in code blocks and images left as placeholders.
- **A Reference's own data.** `yap.reference`'s `reply` may carry `data`, any JSON, which yap passes on unread. A waiting command gets it in the Reply's `references` with the Plugin's name: `{"plugin":"issues","data":{"forge":"github","host":"github.com","repo":"owner/repo","number":12,"url":"…"}}`. yap's own kinds (`commit`, `path`, `lines`, `quote`) stay as they are.
- **Hearing that a Terminal ended** (ADR 0021), for signing in.
- **Reading its settings** (ADR 0020), for `issues.forges`.

## References and Pick

- **A Reference names an Issue; it doesn't carry it.** The chip says `#12 Title`, and the Prompt says `GitHub issue #12 in owner/repo: "Title", https://…`. It never holds the body or the comments: on a public repository anyone can write those, and they'd reach your Agent as if you had written them. The Agent reads the Issue with the CLI, where it knows where the text came from.
- **Pick.** `yap plugin open issues --wait --input '{"pick":true,"label":"ready-for-agent"}'` opens the Card narrowed to that label, with a banner saying an Agent waits, and a Pick button on each Issue. The Backend answers the command with `{ forge, host, repo, number, title, url }`, and the Card closes: the Agent opened it only to ask. Meanwhile the prompt bar is a reply bar, so you can answer in words instead, with Issue References.

The input, each field optional: `repo` (`owner/repo`, or a Place's root), `label`, `state` (`open` or `closed`), `number` to open one Issue, and `pick`.

## Without the CLI, or signed out

The Card says what's missing and offers to fix it in a Terminal, where you see what runs and answer its questions (ADR 0015). Each Forge's adapter gives the command lines; the Card's input never does.

- **Not installed.** Install runs the install for the first package manager found: `brew install gh` with Homebrew, else `sudo apt install gh`, `sudo dnf install gh` or `sudo pacman -S github-cli`, and likewise for `glab` where the manager packages it. With none of them, the Card shows the CLI's install page as a link to copy. Finding the package manager is shared code in the Backends, which the Docker Card can use too.
- **Signed out.** Sign in runs `gh auth login --hostname <host>` or `glab auth login --hostname <host>`. Signing in is interactive (a browser, a code, a token), so it belongs in a Terminal.
- **Asking again.** The Backend opens that Terminal with an `id` (ADR 0021), and when it hears it ended, asks the Forge's `status` again. Without Shell integration it hears nothing, and the Card keeps an Ask again button.

## Considered Options

- **Calling GitHub's and GitLab's APIs from the Backend**: no CLI to install, but yap would have to sign you in and keep a token, which it does nowhere, and learn Enterprise and self-hosted servers itself.
- **A setting the Card writes**, remembering each host's Forge when you choose: a second writer of your settings files (ADR 0020), and a copy of what the CLIs already know, which can disagree with them.
- **An `issue` kind of Reply Reference** in yap: structured too, but yap's Reply format would learn one Plugin's data, where it passes every other Plugin's on unread.
- **The Frontend building the Reference, the URL and Pick's answer**: it has the Issue at hand, but what an Issue is would then live in two places.
- **An installed Plugin, outside yap's binary**: it would test the interface from outside, but wouldn't be there for anyone who doesn't install it.
- **GitHub only, named `github`**: smaller, but GitLab would need a second Plugin, or a rename.
- **Writing from the Card** (comment, label, close): a form, its errors, and the risk of acting on the wrong repository, for what the Agent beside it already does.
- **All repositories in one list**, grouped, as the Docker Card groups Compose projects: long in a Workspace of several, and its counts and filters would mix repositories.
- **A split, the list beside the open Issue**, as the History shows commits: tried in the prototype. A Card beside a Terminal is often narrow, and a split halves it.
- **Unfolding an Issue in its row**, as the Docker Card's projects unfold: long bodies push the rest of the list away.
- **Polling**, as the Docker and History Cards do: a cost against the Forge's hourly budget, with several Cards and repositories.
- **Bodies in References**: the Agent would need no CLI call, but strangers' text would reach it unmarked.
- **Bundling a Markdown renderer in the Plugin**: no new call, but a second renderer that looks unlike a Viewer's.
- **Images fetched by the Backend** as `data:` URLs: the screenshots would show, at the cost of downloads and their sign-in for private repositories.
- **Issues in ⌘P**, as `#12`: quick to reach, but it mixes a Forge's data into a search of the Workspace's files, and makes ⌘P wait on the network.

## Consequences

- The Plugin interface gains `yap.markdown` and a Reference's `data`, for every Plugin.
- `issues` is a Built-in Plugin's name, reserved, and its one setting is `issues.forges`.
- The Card needs `gh` or `glab`, which yap doesn't ship. It says so, and offers to install them.
- The yap skill teaches Agents to open the Card with `pick`, and that a picked Issue comes back as JSON.
- The glossary gains **Issue** and **Forge**.
