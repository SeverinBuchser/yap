// The Theme the window wears (ADR 0011): the core resolves it and says its colours; this sets them
// as `--yap-*` CSS variables and `color-scheme` on the page, and gives the colours to the parts that
// don't take CSS, the Terminals' xterm.js. Nothing else in the page names a colour.

import { W } from "./workspace.js";

/** The colour `key` of the Theme (`accent`, `terminal.red`, `syntax.keyword`: docs/themes.md). */
export const colorOf = (key) => W.theme.colors[key];

/** Sets the Theme's colours on the page. */
export function applyTheme() {
  const root = document.documentElement.style;
  for (const [name, value] of Object.entries(W.theme.variables)) root.setProperty(name, value);
  root.setProperty("color-scheme", W.theme.appearance);
}

const ANSI = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"];

/** The Theme's colours as xterm.js's `theme` option. */
export function terminalTheme() {
  const t = (key) => colorOf(`terminal.${key}`);
  const theme = { background: t("background"), foreground: t("foreground"), cursor: t("cursor"), cursorAccent: t("cursorAccent"), selectionBackground: t("selection") };
  for (const name of ANSI) {
    theme[name] = t(name);
    theme[`bright${name[0].toUpperCase()}${name.slice(1)}`] = t(`bright${name[0].toUpperCase()}${name.slice(1)}`);
  }
  return theme;
}

/** The Theme for a Terminal while it shows the match you're at: the selection looks like one. */
export function findingTheme() {
  const match = colorOf("warning");
  return { ...terminalTheme(), selectionBackground: match, selectionInactiveBackground: match, selectionForeground: colorOf("onAccent") };
}
