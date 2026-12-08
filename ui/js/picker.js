// A picker: a button naming the choice made, and a menu of the others, for where to search and
// which checkout's History to show.

import { h } from "./dom.js";

let open = null;

/** Closes the picker's menu, if it's out. */
export function closePicker() {
  open?.menu.remove();
  open = null;
}

/**
 * A picker of `items()` (`[{ name, … }]`), `current()` being the one picked. `onPick(item)` runs
 * with a choice, `onClose()` whenever the menu closes. Returns its element, with `openMenu()`, and
 * `paint()`, which hides it while there's only one thing to pick.
 */
export function picker({ items, current, onPick, onClose = () => {}, title }) {
  const button = h("button", { class: "chip pick", title, type: "button", onmousedown: (e) => { e.preventDefault(); e.stopPropagation(); button.openMenu(); } });
  button.paint = () => {
    button.hidden = items().length < 2;
    button.replaceChildren(current()?.name ?? "", h("span", { class: "d" }, " ▾"));
  };
  button.openMenu = () => {
    if (button.hidden) return;
    const again = open?.button === button;
    closePicker();
    if (again) { onClose(); return; }
    const list = items();
    const choose = (item) => { closePicker(); onPick(item); button.paint(); onClose(); };
    const menu = h("div", { class: "barmenu pickmenu" },
      list.map((item) => h("button", { class: "mi" + (item.name === current()?.name ? " on sel" : ""), type: "button", onmousedown: (e) => { e.preventDefault(); e.stopPropagation(); choose(item); } }, item.name)));
    document.body.append(menu);
    const r = button.getBoundingClientRect();
    Object.assign(menu.style, { top: `${r.bottom + 6}px`, right: `${Math.max(8, innerWidth - r.right)}px`, maxHeight: `${innerHeight - r.bottom - 20}px` });
    open = { button, menu, onClose, step: (d) => {
      const rows = [...menu.children], at = rows.findIndex((x) => x.classList.contains("sel"));
      rows[at]?.classList.remove("sel");
      const next = rows[(at + d + rows.length) % rows.length];
      next.classList.add("sel");
      next.scrollIntoView({ block: "nearest" });
    }, take: () => { const i = [...menu.children].findIndex((x) => x.classList.contains("sel")); if (list[i]) choose(list[i]); } };
  };
  button.paint();
  return button;
}

addEventListener("mousedown", (e) => {
  if (!open || e.target.closest?.(".pickmenu, .pick")) return;
  const { onClose } = open;
  closePicker();
  onClose();
}, true);

// The menu takes the keys while it's out, wherever the cursor is.
addEventListener("keydown", (e) => {
  if (!open) return;
  if (e.key === "ArrowDown" || e.key === "ArrowUp") open.step(e.key === "ArrowDown" ? 1 : -1);
  else if (e.key === "Enter") open.take();
  else if (e.key === "Escape" || e.key === "Tab") { const { onClose } = open; closePicker(); onClose(); }
  else return;
  e.preventDefault();
  e.stopImmediatePropagation();
}, true);
