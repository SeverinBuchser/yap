// Small DOM helpers shared by every part of the page.

/** An element: `h("div", { class: "x", onclick }, child, "text")`. `html` sets innerHTML. */
export const h = (tag, attrs = {}, ...kids) => {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k.startsWith("on")) el.addEventListener(k.slice(2), v);
    else if (k === "html") el.innerHTML = v;
    else if (v !== false && v != null) el.setAttribute(k, v === true ? "" : v);
  }
  for (const kid of kids.flat(Infinity)) if (kid != null && kid !== false) el.append(kid instanceof Node ? kid : document.createTextNode(kid));
  return el;
};

/** `s` safe to put in HTML, attribute values included. */
export const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

/** The file name of a path. */
export const base = (path) => path.split("/").pop();

/** The folder part of a path, or "" at the root. */
export const dir = (path) => path.split("/").slice(0, -1).join("/");

/** Shows `message` at the foot of the window until you dismiss it. */
export function notice(message) {
  const box = document.getElementById("notices");
  // Said once: an env file's problems come up with every new Terminal.
  if ([...box.children].some((x) => x.firstChild.textContent === message)) return;
  const el = h("div", { class: "notice" }, h("span", {}, message), h("button", { title: "Dismiss", onclick: () => el.remove() }, "✕"));
  box.append(el);
}

/** Shows `message` briefly at the top of the window. */
export function toast(message) {
  const el = document.getElementById("toast");
  el.textContent = message;
  el.style.opacity = 1;
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => (el.style.opacity = 0), 1600);
}
