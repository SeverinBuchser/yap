// The platform's keys. yap's shortcuts are written for macOS: ⌘ plus a key, and ⇧⌘ for the variant.
// On Linux plain Ctrl is the Terminal's and Super the desktop's, so ⌘ is Ctrl+Shift there, and ⇧⌘
// adds Alt: ⌘P is Ctrl+Shift+P, ⇧⌘F is Ctrl+Shift+Alt+F. The page reads that one "⌘" rather than metaKey.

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

const NAMES = { "⏎": "Enter", "⌫": "Backspace" };

/** A shortcut written for macOS, such as "⇧⌘D", in the keys of this platform. */
export function keys(mac) {
  if (MAC) return mac;
  const parts = [];
  if (mac.includes("⌘")) parts.push("Ctrl", "Shift");
  if (mac.includes("⇧")) parts.push("Alt");
  const key = mac.replace(/[⌘⇧]/g, "");
  return [...parts, NAMES[key] ?? key].join("+");
}
