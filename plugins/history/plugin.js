// The History: the commits of one checkout in the Workspace, newest first, with the uncommitted
// Changes on top, and the files the chosen commit changed; a file unfolds into its diff. Narrowed to
// one file, it's that file's History. Three views: Commits, Changes, Both (ADR 0016).
//
// Its Backend (`yap backend history`) reads git: it sends the checkouts, `{ places }`, what to
// show first, `{ show: { root, path, commit } }`, and the log of what's shown, `{ log }`, again
// whenever it changes. The Card asks it `{ show: { root, path } }` for another checkout or file,
// `{ files: { root, hash } }` and `{ diff: { root, hash, path, change } }`, and it answers with the
// same key. Its controls are in the Card's top bar (`yap.setHead`), a Reference goes to yap's prompt
// bar under the Card (`yap.reference`), and Open shows a file in a Viewer (`yap.openFile`).

const VIEWS = [["log", "Commits"], ["commit", "Changes"], ["both", "Both"]];
/** The entry for the uncommitted Changes, listed above the newest commit. */
const WORKING = "working";

const el = (tag, attrs = {}, ...kids) => {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === "html") e.innerHTML = v;
    else if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
    else if (v !== false && v != null) e.setAttribute(k, v === true ? "" : v);
  }
  e.append(...kids.flat().filter((k) => k != null && k !== false && k !== ""));
  return e;
};
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
const base = (path) => path.split("/").pop();
const dir = (path) => path.split("/").slice(0, -1).join("/");
const when = (iso) => new Date(iso).toLocaleString("en-GB", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
const plural = (n, one) => `${n} ${one}${n === 1 ? "" : "s"}`;

// Line icons drawn like yap's own, from `ui/js/icons.js`: the Plugin can't load yap's files.
const svg = (body, size = 14) => `<svg width="${size}" height="${size}" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">${body}</svg>`;
const CHEVRON = svg('<path d="M5.5 3.5L9 7l-3.5 3.5"/>', 12);

/** What the Card shows, and what it has read. */
const S = {
  places: [], root: null, filter: null, view: "log", sel: null, open: null, want: null,
  commits: null, working: [], branch: null, error: null,
  /** The files of each entry, by `root\nhash`: a list, `{ error }`, or `pending`. */
  files: new Map(),
  /** The diff of each file, by `root\nhash\npath`. */
  diffs: new Map(),
};
const pending = Symbol("pending");

const body = document.getElementById("body");

/** The Badges of the checkout at `root`, as they follow a name: " [c] [fix-login]". */
const badgeText = (root) => (S.places.find((p) => p.root === root)?.badges ?? []).map((b) => ` [${b}]`).join("");

/** The entries listed: the uncommitted Changes (when there are some for the filter), then the commits. */
function entries() {
  const working = S.working.filter((f) => !S.filter || f.path === S.filter);
  const top = working.length ? [{ hash: WORKING, subject: "Uncommitted Changes", body: "", refs: [], working: true }] : [];
  return [...top, ...(S.commits || [])];
}

/** Shows the checkout at `root`, narrowed to `filter`, with `commit` selected when given. */
function show(root, filter, commit = null) {
  if (root !== S.root) { S.files.clear(); S.diffs.clear(); S.working = []; }
  Object.assign(S, { root, filter, view: filter || commit ? "commit" : "log", sel: null, open: null, want: commit, commits: null, error: null });
  title();
  paint();
}

/** Asks the Backend to follow the checkout at `root`, narrowed to `filter`. */
function follow(root, filter) {
  show(root, filter);
  yap.send({ show: { root, path: filter } });
}

function title() {
  const badge = S.root ? badgeText(S.root) : "";
  yap.setTitle(S.filter ? `History · ${base(S.filter)}${badge}` : `History${badge}`);
}

/** The log of what's shown came: the commits, the uncommitted Changes and the branch. */
function logged(log) {
  if (log.root !== S.root || (log.path ?? null) !== S.filter) return;
  if (log.error) { S.error = log.error; paint(); return; }
  if (JSON.stringify(log.working) !== JSON.stringify(S.working)) {
    // The uncommitted Changes moved on: read their files and diffs again.
    S.files.delete(`${S.root}\n${WORKING}`);
    for (const k of [...S.diffs.keys()]) if (k.startsWith(`${S.root}\n${WORKING}\n`)) S.diffs.delete(k);
  }
  Object.assign(S, { commits: log.commits, working: log.working, branch: log.branch, error: null });
  const list = entries();
  // A commit the input asked for is selected once it's listed.
  if (S.want) {
    const want = S.want;
    S.want = null;
    if (list.some((c) => c.hash === want)) { select(want); return; }
  }
  if (!list.some((c) => c.hash === S.sel)) select(list[0]?.hash ?? null);
  else paint();
}

/** Chooses the entry `hash`, and unfolds its file when it has only one (or the filter's). */
function select(hash) {
  S.sel = hash;
  S.open = S.filter;
  const files = filesOf(hash);
  if (!S.open && Array.isArray(files) && files.length === 1) S.open = files[0].path;
  paint();
}

/** The files entry `hash` changed: asked of the Backend once. */
function filesOf(hash) {
  if (!hash) return [];
  const k = `${S.root}\n${hash}`;
  if (!S.files.has(k)) {
    S.files.set(k, pending);
    yap.send({ files: { root: S.root, hash } });
  }
  return S.files.get(k);
}

/** The diff of `file` in entry `hash`: asked of the Backend once. */
function diffOf(hash, file) {
  const k = `${S.root}\n${hash}\n${file.path}`;
  if (!S.diffs.has(k)) {
    S.diffs.set(k, pending);
    yap.send({ diff: { root: S.root, hash, path: file.path, change: file.change } });
  }
  return S.diffs.get(k);
}

/** Steps to the entry `step` below (1, older) or above (-1, newer) the one chosen. */
function step(by) {
  const list = entries(), i = list.findIndex((c) => c.hash === S.sel), next = list[i + by];
  if (next) select(next.hash);
}

/** Unfolds the file `by` below (1) or above (-1) the one unfolded in the entry chosen. */
function stepFile(by) {
  const files = S.sel ? filesOf(S.sel) : null;
  if (!Array.isArray(files) || !files.length) return;
  if (S.view === "log") S.view = "commit";
  const i = files.findIndex((f) => f.path === S.open);
  S.open = files[Math.max(0, Math.min(files.length - 1, i < 0 ? (by > 0 ? 0 : files.length - 1) : i + by))].path;
  paint();
  body.querySelector(".cf.on")?.scrollIntoView({ block: "nearest" });
}

function setView(view) {
  S.view = view;
  paint();
}

/** Adds entry `cur` to the next Prompt or Reply, saying which checkout it's in unless that's the
 *  Workspace root's. */
function reference(cur) {
  const what = cur.working ? "the uncommitted changes" : `commit ${cur.short} ("${cur.subject}")`;
  const elsewhere = !S.places.find((p) => p.root === S.root)?.workspaceRoot;
  yap.reference({
    chip: `@${cur.working ? "uncommitted" : cur.short}${badgeText(S.root)}`,
    say: elsewhere ? `${what} in {path}` : what,
    reply: { commit: cur.working ? "uncommitted" : cur.hash },
    file: elsewhere ? { root: S.root, path: "" } : null,
  });
}

function paint() {
  const list = entries(), at = list.findIndex((c) => c.hash === S.sel), cur = list[at];
  yap.setHead([
    { kind: "nav", id: "older", label: "‹", title: "Older (←)", disabled: at < 0 || at >= list.length - 1 },
    { kind: "nav", id: "newer", label: "›", title: "Newer (→)", disabled: at <= 0 },
    { kind: "pick", id: "place", title: "Whose History to show", value: S.root ?? "", options: S.places.map((p) => ({ value: p.root, label: p.name })) },
    S.filter ? { kind: "filter", id: "every", label: base(S.filter), title: `Only the commits that changed ${S.filter}`, clear: "Show every commit" }
      : S.branch ? { kind: "note", label: S.branch } : null,
    { kind: "spacer" },
    { kind: "switch", id: "view", value: S.view, options: VIEWS.map(([value, label]) => ({ value, label })) },
  ].filter(Boolean));
  body.className = `git v-${S.view}`;
  if (S.error) { body.replaceChildren(el("div", { class: "none" }, S.error)); return; }
  if (!S.commits) { body.replaceChildren(el("div", { class: "none" }, S.root ? "Reading the History…" : "Asking the Workspace…")); return; }
  if (!list.length) { body.replaceChildren(el("div", { class: "none" }, S.filter ? `${S.filter} has no commits` : "No commits yet, and nothing changed")); return; }
  const scroll = [...body.querySelectorAll(".cms, .cdw")].map((x) => [x.className, x.scrollTop]);
  // `replaceChildren` would write a null as the text "null".
  body.replaceChildren(...[S.view !== "commit" ? listEl(list, cur) : null, S.view !== "log" && cur ? detailsEl(cur) : null].filter(Boolean));
  for (const [cls, top] of scroll) { const x = body.querySelector(`.${cls}`); if (x) x.scrollTop = top; }
}

function listEl(list, cur) {
  return el("div", { class: "cms" }, list.map((c, i) => el("div", {
    class: "cm" + (c === cur ? " on" : "") + (c.working ? " wt" : ""),
    // In the list alone, picking a commit shows its Changes.
    onclick: () => { if (S.view === "log") S.view = "commit"; select(c.hash); },
  },
    el("span", { class: "lane" + (i === 0 ? " first" : "") + (i === list.length - 1 && c.root ? " last" : "") }, el("i")),
    el("div", { class: "cm-main" },
      el("div", { class: "cm-subj" }, el("span", { class: "s" }, c.subject), c.refs.map((r) => el("span", { class: "ref-tag" + (r.startsWith("HEAD") ? " head" : "") }, r))),
      el("div", { class: "cm-meta" }, c.working ? `${plural(S.working.length, "file")} changed, not committed` : `${c.short} · ${c.author} · ${when(c.date)}`)))));
}

function detailsEl(cur) {
  const files = filesOf(cur.hash);
  const shown = files === pending ? [el("div", { class: "cf-none" }, "Reading the files…")]
    : files.error ? [el("div", { class: "cf-none" }, files.error)]
    : [el("div", { class: "cd-files" }, `${plural(files.length, "file")} changed`), ...files.flatMap((f) => fileEls(cur, f))];
  return el("div", { class: "cdw" },
    el("div", { class: "cd-head" },
      el("div", { class: "cd-subj" }, cur.subject),
      cur.body ? el("div", { class: "cd-body" }, cur.body) : null,
      el("div", { class: "cd-meta" },
        cur.working ? el("span", {}, "Not committed yet") : [el("span", { class: "hash", title: cur.hash }, cur.short), el("span", {}, `${cur.author} · ${when(cur.date)}`)],
        el("div", { class: "spacer" }),
        el("button", { class: "chip mini", title: "Reference this in the next prompt", onclick: () => reference(cur) }, "Reference"))),
    ...shown);
}

function fileEls(cur, f) {
  const open = S.open === f.path;
  const letter = f.change[0].toUpperCase();
  const row = el("div", { class: "cf" + (open ? " on" : ""), onclick: () => { S.open = open ? null : f.path; paint(); } },
    el("span", { class: "chev", html: CHEVRON }), el("span", { class: `gst st-${letter}` }, letter),
    el("span", { class: "cf-path", title: f.path, html: `${dir(f.path) ? `<span class="d">${esc(dir(f.path))}/</span>` : ""}${esc(base(f.path))}` }),
    el("span", { class: "stat" }, f.lines ? [el("i", {}, `+${f.lines[0]}`), " ", f.lines[1] ? el("u", {}, `−${f.lines[1]}`) : null] : el("span", { class: "d" }, "binary")),
    f.change !== "deleted" ? el("button", { class: "chip mini", title: "Open the file as it is now, in a new Card", onclick: (e) => { e.stopPropagation(); yap.openFile({ root: S.root, path: f.path }); } }, "Open") : null);
  if (!open) return [row];
  const data = diffOf(cur.hash, f);
  if (data === pending) return [row, el("div", { class: "cf-none" }, "Reading the diff…")];
  if (data.error) return [row, el("div", { class: "cf-none" }, data.error)];
  if (data.binary) return [row, el("div", { class: "cf-none" }, "A binary file: no diff to show.")];
  return [row, diffView(f.path, data)];
}

// ---------- the diff: as yap's own, from `ui/js/render.js` ----------
/** The largest table the line diff fills (old lines × new lines in the changed middle). */
const MAX_DIFF_CELLS = 4_000_000;

/** A line diff of `a` and `b`: `[{ t: " " | "+" | "-", a, b, text }]` with 1-based line numbers,
 *  or null when the changed middle is too big. */
function diffLines(a, b) {
  const A = a ? a.split("\n") : [], B = b ? b.split("\n") : [];
  if (a.endsWith("\n")) A.pop();
  if (b.endsWith("\n")) B.pop();
  let start = 0;
  while (start < A.length && start < B.length && A[start] === B[start]) start++;
  let endA = A.length, endB = B.length;
  while (endA > start && endB > start && A[endA - 1] === B[endB - 1]) { endA--; endB--; }
  const n = endA - start, m = endB - start;
  if (n * m > MAX_DIFF_CELLS) return null;
  const L = Array.from({ length: n + 1 }, () => new Uint32Array(m + 1));
  for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--) L[i][j] = A[start + i] === B[start + j] ? L[i + 1][j + 1] + 1 : Math.max(L[i + 1][j], L[i][j + 1]);
  const out = [];
  for (let k = 0; k < start; k++) out.push({ t: " ", a: k + 1, b: k + 1, text: A[k] });
  let i = 0, j = 0;
  while (i < n || j < m) {
    if (i < n && j < m && A[start + i] === B[start + j]) { out.push({ t: " ", a: start + i + 1, b: start + j + 1, text: A[start + i] }); i++; j++; }
    else if (j < m && (i >= n || L[i][j + 1] >= L[i + 1][j])) { out.push({ t: "+", b: start + j + 1, text: B[start + j] }); j++; }
    else { out.push({ t: "-", a: start + i + 1, text: A[start + i] }); i++; }
  }
  for (let k = 0; k < A.length - endA; k++) out.push({ t: " ", a: endA + k + 1, b: endB + k + 1, text: A[endA + k] });
  return out;
}

/** The diff of the file at `path`, `{ text, originalText }`, three lines of context around each change. */
function diffView(path, file) {
  const lines = diffLines(file.originalText, file.text);
  if (!lines) return el("div", { class: "cf-none" }, "Too many changed lines to show here");
  if (!lines.some((l) => l.t !== " ")) return el("div", { class: "cf-none" }, "No changes in this file");
  const keep = lines.map((_, i) => lines.slice(Math.max(0, i - 3), i + 4).some((y) => y.t !== " "));
  const rows = [];
  let folded = false;
  lines.forEach((line, i) => {
    if (!keep[i]) {
      if (!folded) rows.push(el("tr", { class: "hunk" }, el("td", { colspan: 4 }, "⋯")));
      folded = true;
      return;
    }
    folded = false;
    rows.push(el("tr", { class: line.t === "+" ? "add" : line.t === "-" ? "del" : "" },
      el("td", { class: "n" }, String(line.a ?? "")), el("td", { class: "n" }, String(line.b ?? "")), el("td", { class: "sg" }, line.t),
      el("td", { html: yap.highlight(line.text, path) || " " })));
  });
  return el("div", { class: "diff" }, el("table", {}, el("tbody", {}, rows)));
}

// ---------- keys: while the Card has the cursor ----------
addEventListener("keydown", (e) => {
  if (e.metaKey || e.ctrlKey || e.altKey || e.target.closest?.("select, input")) return;
  if (e.key === "Escape") yap.close();
  // ⇧↑ and ⇧↓ go through the chosen entry's files, unfolding each.
  else if (e.shiftKey && (e.key === "ArrowUp" || e.key === "ArrowDown")) stepFile(e.key === "ArrowUp" ? -1 : 1);
  else if (e.key === "ArrowUp" || e.key === "ArrowDown") step(e.key === "ArrowUp" ? -1 : 1);
  // ⏎ in the list alone shows the entry's Changes, as a click does.
  else if (e.key === "Enter" && S.view === "log" && S.sel) setView("commit");
  else if (e.key === "ArrowLeft" || e.key === "ArrowRight") step(e.key === "ArrowLeft" ? 1 : -1);
  else if (e.key === "Tab") { const keys = VIEWS.map(([k]) => k); setView(keys[(keys.indexOf(S.view) + 1) % keys.length]); }
  else return;
  e.preventDefault();
});

yap.register({
  open() { title(); paint(); },
  /** An item of the top bar was used. */
  head(id, value) {
    if (id === "older") step(1);
    else if (id === "newer") step(-1);
    else if (id === "place" && S.places.some((p) => p.root === value)) follow(value, null);
    else if (id === "every") follow(S.root, null);
    else if (id === "view" && VIEWS.some(([key]) => key === value)) setView(value);
  },
  receive(message) {
    if (!message || typeof message !== "object") return;
    if (message.places) { S.places = message.places; title(); paint(); }
    else if (message.show) show(message.show.root, message.show.path ?? null, message.show.commit ?? null);
    else if (typeof message.error === "string") { S.error = message.error; paint(); }
    else if (message.log) logged(message.log);
    else if (message.files) {
      const { root, hash } = message.files;
      S.files.set(`${root}\n${hash}`, message.files.error ? { error: message.files.error } : message.files.files);
      if (root === S.root && hash === S.sel) {
        const files = message.files.files;
        if (!S.open && Array.isArray(files) && files.length === 1) S.open = files[0].path;
        paint();
      }
    } else if (message.diff) {
      const { root, hash, path } = message.diff;
      S.diffs.set(`${root}\n${hash}\n${path}`, message.diff);
      if (root === S.root && hash === S.sel) paint();
    }
  },
});
