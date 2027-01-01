// The platform's keys. yap's shortcuts are written for macOS: ⌘ plus a key, and ⇧⌘ for the variant.
// On Linux plain Ctrl is the Terminal's and Super the desktop's, so ⌘ is Ctrl+Shift there, and ⇧⌘
// adds Alt: ⌘P is Ctrl+Shift+P, ⇧⌘F is Ctrl+Shift+Alt+F. The page reads that one "⌘" rather than metaKey.
// Every key yap catches is a Command's (ADR 0019): `dispatchKey` runs it from the table of Commands.

import { COMMANDS, applies, runCommand } from "./commands.js";

export const MAC = /Mac/i.test(navigator.platform) || /Macintosh/.test(navigator.userAgent);

// For the stylesheet: the title bar leaves room for macOS's window buttons only.
document.documentElement.dataset.platform = MAC ? "mac" : "linux";

/** The key a physical key is, without the Shift and Alt held with it: `e.key` would be "P" or "<". */
const LINUX_KEYS = { Comma: ",", Minus: "-", Equal: "=", Backspace: "Backspace", Enter: "Enter" };
function linuxKey(e) {
  const letter = /^Key([A-Z])$/.exec(e.code);
  if (letter) return letter[1].toLowerCase();
  const digit = /^Digit(\d)$/.exec(e.code);
  if (digit) return digit[1];
  return LINUX_KEYS[e.code] ?? e.key;
}

/** What a key event is to yap's shortcuts: `cmd` is whether ⌘ is held (alone on macOS, with no Ctrl
 *  or Alt, as a Terminal never gets it), `shift` the ⇧ of ⇧⌘ (Alt on Linux), and `key` the key, in
 *  lower case for letters. */
export function chord(e) {
  if (MAC) return { cmd: e.metaKey && !e.ctrlKey && !e.altKey, shift: e.shiftKey, key: e.key.length === 1 ? e.key.toLowerCase() : e.key };
  return { cmd: e.ctrlKey && e.shiftKey && !e.metaKey, shift: e.altKey, key: linuxKey(e) };
}

/** Whether a click is the ⌘-click that opens in a new Card: ⌘ on macOS, Ctrl on Linux. */
export const newCardClick = (e) => (MAC ? e.metaKey : e.ctrlKey);

/** Whether a click opens the web link under it in a Terminal: ⌘-click on macOS, Ctrl+Shift-click on
 *  Linux, where a plain Ctrl-click is the Program's. */
export const linkClick = (e) => (MAC ? e.metaKey : e.ctrlKey && e.shiftKey);

const NAMES = { "⏎": "Enter", "⌫": "Backspace" };

/** A shortcut written for macOS, such as "⇧⌘D", or a chord of two ("⌘K ⏎"), in the keys of this
 *  platform. */
export function keys(mac) {
  if (MAC) return mac;
  if (mac.includes(" ")) return mac.split(" ").map(keys).join(" ");
  const parts = [];
  if (mac.includes("⌘")) parts.push("Ctrl", "Shift");
  if (mac.includes("⇧")) parts.push("Alt");
  const key = mac.replace(/[⌘⇧]/g, "");
  return [...parts, NAMES[key] ?? key].join("+");
}

/** The key `command` shows, in this platform's keys, or "" without one. */
export function shortcut(command) {
  const key = [command.key ?? []].flat()[0];
  return key ? keys(key) : "";
}

/** What a key written for macOS ("⇧⌘D", "⏎") is, as `chord` reads a key event. */
function parse(mac) {
  const key = mac.replace(/[⌘⇧]/g, "");
  return { cmd: mac.includes("⌘"), shift: mac.includes("⇧"), key: NAMES[key] ?? key.toLowerCase() };
}

/** Whether chord `k` is the key `spec` (from `parse`), ⇧ held or not with `anyShift`. */
const matches = (spec, k, anyShift = false) => spec.cmd === k.cmd && (anyShift || spec.shift === k.shift) && spec.key === k.key;

/** Keys that only modify another, which don't end a chord. */
const MODIFIERS = ["Meta", "Control", "Shift", "Alt"];

/** After the first key of a chord: the Commands it may be, each with the key that ends it. */
let chordStarted = null;

/**
 * Runs the Command whose key `e` is, `card` having Focus, if one applies there. Returns whether it
 * took the key: it ran a Command, or the key starts a chord (⌘K) and waits for the next.
 */
export function dispatchKey(e, card) {
  const k = chord(e);
  if (chordStarted && !MODIFIERS.includes(e.key)) {
    const started = chordStarted;
    chordStarted = null;
    const ends = started.find(({ second }) => matches(second, k));
    if (ends) { runCommand(ends.command, card); return true; }
  }
  const chords = [];
  for (const command of COMMANDS) {
    if ((command.menu && MAC) || !applies(command, card)) continue;
    for (const key of [command.key ?? []].flat()) {
      const [first, second] = key.split(" ").map(parse);
      if (!matches(first, k, command.anyShift)) continue;
      if (!second) { runCommand(command, card); return true; }
      chords.push({ command, second });
    }
  }
  if (!chords.length) return false;
  chordStarted = chords;
  return true;
}
