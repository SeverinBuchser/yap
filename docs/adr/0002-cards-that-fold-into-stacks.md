# Viewers are Cards in a Layout that folds into Stacks with CSS

yap shows a Project's files in Viewers beside the terminal (issue #1). The terminal and every Viewer are Cards, arranged by hand in a Layout of Splits and Stacks. The Layout you arrange is never changed to fit the window: each Split is a CSS size container, and a container query written for it folds it into a Stack (one Card shown, tabs for the rest) while its Cards don't fit at their minimum sizes, and unfolds it when they do again. Stacks inside a folded Split join its Stack. Resizing the window runs no script.

The Project is the git repository the Session's Working directory is in, or that folder outside git, read from the running Program so it follows `cd` (superseded by ADR 0004: the window owns the Project). A Change is shown against `HEAD`. Open Viewers reload when their file changes on disk. The Layout isn't kept between launches: yap starts with the terminal alone (superseded by issue #11: yap restores it).

The prototype that settled this is on the `prototype/file-viewer` branch.

## Considered Options

- **An overlay over the terminal**: covers what Claude Code is printing while you read.
- **A fixed split** (terminal left, files right): no room for a second file, and nothing to do when the window is narrow.
- **Rearranging the Layout in script when the window resizes**: it loses the arrangement you made, and the window jumps while you drag its edge.

## Consequences

- `layout.js` writes one rule per Split into `<style id="folds">` whenever the Layout changes, and simulates the same flexbox sizing to tell whether a new Card would fit, and to outline where every Card will be before a drop (#29). The simulation moves no real Card, since moving a Plugin's Card reloads its page (ADR 0009).
- Every Split you make is a level of its own (a row inside a row stays one), so each folds on its own.
- Minimum sizes are constants in `layout.js` (Viewer) and measured from the font (terminal: 60 columns by 12 rows).
- The page reads files only through `yap-core`'s Project, which refuses paths and links that lead outside it.
