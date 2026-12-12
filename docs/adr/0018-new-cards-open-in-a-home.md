# New Cards open in a Home, never over their Opener

yap placed a Card you didn't put somewhere yourself by one of two rules. `yap open`, `yap plugin open`, ⌘P, the Find Card, the Settings Card and a Terminal a command starts became a new tab on the Card with Focus (#5). A peek's click, ⌘-click and a Plugin's `openFile` went beside the Viewer used last, on the first side where nothing folds, else as a tab there. Both hang off what you touched last, and neither is a stable place. When Claude runs `yap open plan.md --wait`, the Card with Focus is Claude's own Terminal, so the Viewer it waits on covers it. With many Splits, the side the second rule finds is hard to predict, and every Card it places makes a new Split level, so the Layout grows deeper on its own.

So a Card opened without a place picked goes to one place, its **Home**, and never covers its **Opener**. yap splits only when no place is left. You don't choose the Home: it follows what you use.

## The rules

1. **The Opener.** The Card a new Card was opened from: the Terminal a command runs in (`YAP_TERMINAL`), the Card whose button, link or Action was used, or the Plugin's Card that called `yap.openFile`. A command run outside yap has none. Neither do ⌘P, ⌘, and ⇧⌘F, even though a Card has Focus when you press them: the Home is never a Terminal, so they can't cover one anyway.
2. **Never cover.** A new Card never goes into the Stack of its Opener, or into a Stack holding a Card that something waits on (`--wait`). Both are often waiting for you to read or Reply. So the History an Action opens goes beside the Viewer it was used from, not over it.
3. **The Home.** A Card that isn't a Terminal joins, as a tab, the place of the non-Terminal Card used last that rule 2 allows, whatever its kind: a Viewer, a Plugin's Card, the Settings Card. That place is the Card's own Stack, or the Card alone, which becomes one. It's never the outermost folded Split, so the Layout you arranged comes back when there's room. A Terminal does the same with the Terminal used last. No Split is made and no Card changes size.
4. **Split only when there's nowhere to go.** When rule 3 finds no place, the new Card goes beside the Opener, else beside the Card with Focus, else beside everything. It goes on that place's long side (right when it's wider than tall, else below) and takes half of it (#29). The next Card then finds a Home there. A single Terminal still gets a Viewer beside it, but opening Cards never builds deep Layouts.
5. **The Loose Viewer.** A Viewer opened only to look is **loose**, its tab title in italics: a click on a peek, a file picked in ⌘P or the Search, a file opened from a Plugin's Card or the History. The next file opened that way closes it and opens a new Loose Viewer at the Home, with an empty back and forward history. You keep a Loose Viewer, so it's no longer loose, by double-clicking its tab or top bar, dragging it, following a link in it, adding a Reference from it, sending a Prompt from its prompt bar, or with ⌘K Enter while it has Focus. A window has at most one Loose Viewer. These open a Viewer that isn't loose: a file from `yap open` (an Agent shows it on purpose), ⌘-click (a new Card, on purpose), and a split button's or prompt bar's side. A link followed in a Viewer still opens in that Viewer, in its back and forward history.
6. **Focus.** A Card you open yourself takes Focus. A Card a command opens (`yap open`, `yap plugin open`, `yap terminal`) takes Focus only when the command waits (`--wait`), since you'll Reply from it. Otherwise it's shown in its Stack and Focus stays where it was, so what you type keeps going to the Terminal.
7. **Show where it went.** A new Card that doesn't take Focus flashes an outline on the place it landed in, the one the drop previews draw (#29), so it's found in a folded place or far along a tab strip. One that takes Focus needs none: its highlight shows where it is.

What stays: a Card you place yourself (the split button, a drop, the prompt bar's "new Terminal right/below") goes where you put it. One Card per thing stays too: a file shown in a Viewer comes forward (`showFile`), as do the Find Card, the Settings Card and a Plugin's Card an Action reuses.

## Considered Options

- **Keep the tab on the Card with Focus**: it covers the Terminal that asked, which is the common case with an Agent.
- **Keep finding a free side**: the Card lands somewhere new each time, and the Layout deepens with every Card.
- **Always beside the Opener**: as unpredictable as a free side once there are a few Splits, and a Split per Card.
- **A Home per kind of Card** (Viewers with Viewers, Plugin Cards with Plugin Cards): more places to keep track of, for little gain. Only Terminals get their own, since a Terminal is where you work, not what you read.
- **A Home you pin, and a mark showing it**: a button, a fan choice, a ⌘P command, a ghost tab, a ribbon, a dog-ear, a map of the Layout in the title bar were all tried (#41, branch `prototype/41-pin-home`). Each put a control and a mark on screen for something that should just follow what you use. Where Cards go is yap's call, not one more setting to keep in mind.
- **Terminals split beside the Terminal used last**, to watch two Sessions at once: a Split you can make yourself with the split button; doing it for every Terminal a command opens deepens the Layout.
- **Enter or ⌘S to keep a Loose Viewer**: ⌘K Enter is VS Code's "Keep Editor", which is where the Loose Viewer comes from, and ⌘S reads as saving, which a Viewer can't do.
- **No Loose Viewer, close Viewers by hand**: the Home's tab strip fills with files glanced at once.

## Consequences

- `addTab` (`ui/js/main.js`) and `addCard`'s branch without a side (`ui/js/layout.js`) become one function. The side search with `wouldFit` goes, and `wouldFit` stays for drops.
- Every request to open a Card names its Opener, and whether it waits: a CLI request already carries its Terminal (`crates/yap/src/cli.rs`).
- A Card can be shown in its Stack without taking Focus. Today the Card used last is both what a Stack shows and the Focus.
- An untargeted `openFile` no longer swaps the file in the Viewer used last. It goes to a Loose Viewer at the Home. A Viewer you're reading keeps its file.
- ⌘K Enter is yap's first chord. It's caught only while a Loose Viewer has Focus, so a Terminal still gets ⌘K, which some shells use to clear the screen.
- Whether a Viewer is loose is saved with the Layout.
- The Glossary gains **Home**, **Opener** and **Loose Viewer**. "Kept" gets no entry: the Loose Viewer's says "until you keep it".
