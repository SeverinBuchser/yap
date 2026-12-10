// The Docker container list: the containers `docker ps -a` reports, grouped by Compose project in
// collapsible rows, with standalone containers on their own. Its Backend (`yap backend docker`)
// sends the list whenever it changes, or `{ error }` when Docker can't be asked, runs `docker
// start`, `stop` and `restart` for the buttons' `{ start | stop | restart: [IDs] }`, and opens a
// Terminal with a shell in a container for `{ shell: ID }`. A running container's `Shell` is the
// richest shell it has, once the Backend found it. Names and IDs copy with a button.
const el = (tag, attrs = {}, ...kids) => {
  const e = Object.assign(document.createElement(tag), attrs);
  e.append(...kids.filter((k) => k != null));
  return e;
};
const open = new Set();      // Compose projects shown expanded; the rest stay collapsed
const pending = new Map();   // container ID → the state it was asked to reach
let last = [];
let onlyRunning = false;
const filter = document.getElementById("filter");
filter.onclick = (e) => {
  const b = e.target.closest("button");
  if (!b) return;
  onlyRunning = b.dataset.f === "running";
  filter.querySelectorAll("button").forEach((x) => x.classList.toggle("on", x === b));
  draw(last);
};

// Line icons drawn like yap's own: a 14px box, 1.3px strokes.
const svg = (body, size = 14) => `<svg width="${size}" height="${size}" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">${body}</svg>`;
const ICON = {
  start: svg('<path d="M4.5 2.8v8.4L11 7z"/>'),
  stop: svg('<rect x="3.5" y="3.5" width="7" height="7" rx="1.2"/>'),
  restart: svg('<path d="M11.5 7a4.5 4.5 0 1 1-1.3-3.2"/><path d="M11 1.8v2.4H8.6"/>'),
  // The same as yap's own chevron, in `ui/js/icons.js`: the Plugin can't load yap's files.
  chevron: svg('<path d="M5.5 3.5L9 7l-3.5 3.5"/>', 12),
  // yap's own Terminal icon, from `ui/js/icons.js`.
  shell: svg('<rect x="1.5" y="2" width="11" height="10" rx="1.5"/><path d="M4 5.5l2 1.5-2 1.5M7.5 9h2.5"/>'),
  copy: svg('<rect x="4.5" y="4.5" width="7.5" height="7.5" rx="1.5"/><path d="M9.5 4.5V3a1 1 0 0 0-1-1H3a1 1 0 0 0-1 1v5.5a1 1 0 0 0 1 1h1.5"/>'),
  copied: svg('<path d="M3 7.5l2.5 2.5L11 4.5"/>'),
  failed: svg('<path d="M3.5 3.5l7 7M10.5 3.5l-7 7"/>'),
  busy: svg('<circle cx="7" cy="7" r="4.5" stroke-dasharray="3 2.2"/>'),
};

/** `docker ps` gives labels as one "k=v,k=v" string. */
const labels = (c) => Object.fromEntries((c.Labels || "").split(",").map((kv) => {
  const i = kv.indexOf("=");
  return i < 0 ? [kv, ""] : [kv.slice(0, i), kv.slice(i + 1)];
}));
const isRunning = (c) => c.State === "running";
/** Docker prints every binding; keep the host side, once each. */
const ports = (c) => [...new Set((c.Ports || "").split(", ").map((p) => p.match(/:(\d+(?:-\d+)?)->(\d+(?:-\d+)?)/)).filter(Boolean).map((m) => `${m[1]}:${m[2]}`))].join(", ") || "—";
/** A container's health check, as its status text says: "starting", "unhealthy", or "" without one. */
const health = (c) => (/\(health: starting\)/.test(c.Status || "") ? "starting" : /\(unhealthy\)/.test(c.Status || "") ? "unhealthy" : "");

/** A container's status as one of yap's Terminal status colours, or "" for stopped cleanly:
 *  done = running, working = health check starting, blocked = restarting, paused or unhealthy,
 *  error = dead or exited with a failure. Exiting by a signal (130, 137, 143) is being stopped. */
function status(c) {
  if (c.State === "running") return health(c) === "starting" ? "s-working" : health(c) === "unhealthy" ? "s-blocked" : "s-done";
  if (["restarting", "paused", "removing"].includes(c.State)) return "s-blocked";
  if (c.State === "dead") return "s-error";
  const code = Number(((c.Status || "").match(/^Exited \((\d+)\)/) || [])[1] || 0);
  return code && ![130, 137, 143].includes(code) ? "s-error" : "";
}
/** A group's colour: the worst of its containers, and blocked when only some run. */
function groupStatus(list) {
  const all = list.map(status);
  for (const s of ["s-error", "s-working", "s-blocked"]) if (all.includes(s)) return s;
  const up = all.filter((s) => s === "s-done").length;
  return up === list.length ? "s-done" : up ? "s-blocked" : "";
}
/** Asks the Backend to `docker <verb>` the containers `ids`, and marks them busy until the list
 *  shows them in the state that verb leads to. */
function act(verb, ids) {
  ids = ids.filter((id) => !pending.has(id));
  if (!ids.length) return;
  ids.forEach((id) => pending.set(id, verb === "stop" ? "exited" : "running"));
  yap.send({ [verb]: ids });
  draw(last);
}
const button = (verb, tip, onClick) => {
  const b = el("button", { className: "act " + verb, title: tip, innerHTML: ICON[verb] });
  b.onclick = (e) => { e.stopPropagation(); onClick(); };
  return b;
};
/** The actions for `list`, one container or a `group`'s (even a group of one), each in its own
 *  slot so the same icon lines up on every row: a shell, when one container has one; restart, when
 *  any runs; then stop when any runs, else start. A slot that doesn't apply stays empty, and the
 *  last holds one busy mark while any of them is waiting on Docker. */
function actions(list, group = false) {
  const ids = list.map((c) => c.ID), up = list.filter(isRunning).map((c) => c.ID);
  const what = group ? " all" : "";
  const empty = () => el("i", { className: "act slot" });
  const kids = ids.some((id) => pending.has(id))
    ? [empty(), empty(), el("button", { className: "act", disabled: true, title: "waiting for Docker…", innerHTML: ICON.busy })]
    : [
      !group && list[0].Shell ? button("shell", `Open a shell (${list[0].Shell}) in a Terminal`, () => yap.send({ shell: list[0].ID })) : empty(),
      up.length ? button("restart", "Restart" + what, () => act("restart", ids)) : empty(),
      up.length ? button("stop", "Stop" + what, () => act("stop", up)) : button("start", "Start" + what, () => act("start", ids)),
    ];
  return el("td", { className: "acts" }, el("span", {}, ...kids));
}
/** Copies `text`, and says whether it could: the Card is a sandboxed frame, which may not be let
 *  near the clipboard, so this tries the Clipboard API and then the copy command. */
async function copyText(text) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    // Not allowed here: the copy command may be.
  }
  const area = el("textarea", { value: text });
  area.style.cssText = "position:fixed;opacity:0";
  document.body.append(area);
  area.select();
  let done = false;
  try { done = document.execCommand("copy"); } catch { /* it's said below */ }
  area.remove();
  return done;
}
/** `shown`, cut short when it's long, and after it a button that copies `text`, the `what`. The
 *  button shows a tick once it copied, or a cross when the Card wasn't let copy. */
function copyLine(shown, text, what) {
  const tip = `Copy the ${what}`;
  const copy = el("button", { className: "act copy", title: tip, innerHTML: ICON.copy });
  copy.onclick = async (e) => {
    e.stopPropagation();
    const done = await copyText(text);
    copy.innerHTML = done ? ICON.copied : ICON.failed;
    copy.classList.add(done ? "copied" : "failed");
    copy.title = done ? "Copied" : "yap didn't let the Card copy";
    setTimeout(() => {
      copy.innerHTML = ICON.copy;
      copy.classList.remove("copied", "failed");
      copy.title = tip;
    }, 1500);
  };
  return el("div", { className: "copyline" }, el("span", { className: "clip", title: text, textContent: shown }), copy);
}
/** A container's short ID, with its copy button. */
const idLine = (c) => copyLine(c.ID.slice(0, 12), c.ID, "container ID");
/** A row's name: a chevron slot (`chev`, a group's button, else empty), the status dot, the name
 *  with a button that copies `copy`, and under it an optional `sub` line, the container's `id` line
 *  that a narrow Card shows in place of its Container ID column (and of `sub`), and the `compact`
 *  line it shows in place of its other hidden columns. Every row has the same slots, so all names
 *  line up. */
function nameCell({ chev, dot, tip, title, copy, sub, id, compact }) {
  const line = (className, textContent) => el("div", { className: "clip " + className, textContent });
  if (id) id.classList.add("narrow-id", "faint", "mono");
  return el("div", { className: "name", title: tip },
    chev || el("span", { className: "chev" }),
    el("span", { className: "dot " + dot }),
    el("div", {},
      copyLine(title, copy, chev ? "project name" : "container name"),
      sub ? line("faint mono" + (id ? " wide-sub" : ""), sub) : null,
      id,
      compact ? line("faint mono compact", compact) : null));
}
/** A cell of column `col` with `text`, cut short with an ellipsis when it's long. */
const cell = (col, className, text) => el("td", { className: `${col} ${className}` }, el("div", { className: "clip", title: text, textContent: text }));
function containerRow(c, child) {
  const title = child ? labels(c)["com.docker.compose.service"] || c.Names : c.Names;
  const compact = [c.Image, ports(c)].filter((t) => t !== "—").join(" · ");
  return el("tr", { className: "row" + (child ? " child" : "") },
    el("td", {}, nameCell({ dot: status(c), tip: c.Status, title, copy: c.Names, sub: child ? c.Names : null, id: idLine(c), compact })),
    el("td", { className: "col-id mono faint" }, idLine(c)),
    cell("col-image", "mono", c.Image),
    cell("col-ports", "mono", ports(c)),
    actions([c]));
}
function groupRows(name, list) {
  const up = list.filter(isRunning).length;
  const groupPorts = [...new Set(list.map(ports).filter((p) => p !== "—"))].join(", ");
  const expanded = open.has(name);
  // A button, so the keyboard can open and close the group too: its click reaches the row.
  const chev = el("button", { className: "chev", innerHTML: ICON.chevron, title: expanded ? "Collapse" : "Expand" });
  chev.setAttribute("aria-expanded", expanded);
  chev.dataset.group = name;
  const head = el("tr", { className: "group" + (expanded ? " open" : "") },
    el("td", {}, nameCell({ chev, dot: groupStatus(list), tip: `${up} of ${list.length} running`, title: name, copy: name, compact: groupPorts })),
    el("td", { className: "col-id" }), el("td", { className: "col-image" }),
    cell("col-ports", "mono", groupPorts || "—"),
    actions(list, true));
  head.onclick = () => {
    const focused = document.activeElement === chev;
    open.has(name) ? open.delete(name) : open.add(name);
    draw(last);
    // Drawing replaced the row: keep the keyboard on its new chevron.
    if (focused) [...document.querySelectorAll("button.chev")].find((b) => b.dataset.group === name)?.focus();
  };
  return [head, ...(open.has(name) ? list.map((c) => containerRow(c, true)) : [])];
}

/** Says why there's no list: Docker isn't installed, or isn't running. */
function problem(text) {
  document.getElementById("table").hidden = true;
  document.getElementById("empty").hidden = true;
  Object.assign(document.getElementById("problem"), { hidden: false, textContent: text });
  document.getElementById("meta").textContent = "";
  yap.setTitle("docker");
}

function draw(list) {
  if (!Array.isArray(list)) return;
  last = list;
  document.getElementById("table").hidden = false;
  document.getElementById("problem").hidden = true;
  for (const [id, want] of pending) {
    const c = list.find((x) => x.ID === id);
    if (!c || (want === "running") === isRunning(c)) pending.delete(id);
  }
  const shown = onlyRunning ? list.filter(isRunning) : list;
  const groups = new Map(), alone = [];
  for (const c of shown) {
    const project = labels(c)["com.docker.compose.project"];
    if (project) (groups.get(project) || groups.set(project, []).get(project)).push(c);
    else alone.push(c);
  }
  const items = [...[...groups].map(([name, cs]) => ({ name, rows: groupRows(name, cs.sort((a, b) => a.Names.localeCompare(b.Names))) })),
    ...alone.map((c) => ({ name: c.Names, rows: [containerRow(c, false)] }))]
    .sort((a, b) => a.name.localeCompare(b.name));
  document.getElementById("rows").replaceChildren(...items.flatMap((i) => i.rows));
  document.getElementById("empty").hidden = shown.length > 0;
  const up = list.filter(isRunning).length;
  document.getElementById("meta").textContent = `${up} running of ${list.length} · changed ${new Date().toLocaleTimeString()}`;
  yap.setTitle(`docker (${up})`);
}

yap.register({
  open() { yap.setTitle("docker"); },
  receive(message) {
    if (message && typeof message.error === "string") problem(message.error);
    else draw(message);
  },
});
