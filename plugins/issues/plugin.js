// The issues Card: the Issues of one repository of the Workspace, on its Forge. Drill in: the list
// fills the Card, and an opened Issue takes its place until ‹ or Esc (ADR 0022).
//
// Its Backend (`yap backend issues`) owns the Issues: it sends `{ repositories }`, `{ view }`, what's
// shown, `{ issue }`, an opened one, `{ show }`, one to open, `{ pick }`, whether an Agent waits for
// one, and `{ error }`. This only draws them, and sends back what you did: `{ repo }`, `{ state }`,
// `{ label }`, `{ open }`, `{ browse }`, `{ pick }`, `{ signIn }`, `{ install }` and
// `{ refresh: { open } }`. Reference hands an
// Issue's, as the Backend made it, to yap's prompt bar. Find narrows the listed Issues here, by title or number.

/** The Theme's colours a label can take: its name picks one, the same name always the same. */
const PALETTE = ["info", "accent", "highlight", "warning", "success", "error"];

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

const dom = Object.fromEntries(["waiting", "find", "query", "list", "detail", "state", "toast"].map((id) => [id, document.getElementById(id)]));

/** What the Card shows. `opened` is the number of the Issue opened, and `issue` what came of it. */
const S = { repositories: [], view: null, opened: null, issue: null, scroll: 0, pick: false };

const colour = (name) => `--yap-${PALETTE[[...name].reduce((sum, c) => (sum * 31 + c.codePointAt(0)) >>> 0, 0) % PALETTE.length]}`;

/** Narrows the list to `label`, or widens it again with `null`. */
const narrow = (label) => yap.send({ label });

function labels(issue) {
  return issue.labels.map(({ name, title }) => el("button", {
    class: "label", style: `--c: var(${colour(name)})`, title,
    onclick: (e) => { e.stopPropagation(); narrow(name); },
  }, name));
}

/** The line under an Issue's title. */
function meta(issue) {
  return el("div", { class: "meta" },
    el("span", { class: "num" }, issue.numberText),
    issue.openedBy ? el("span", {}, issue.openedBy) : null,
    issue.assignee ? el("span", {}, issue.assignee) : null,
    labels(issue),
    issue.commentsText ? el("span", {}, issue.commentsText) : null);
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
  const area = el("textarea", {});
  area.value = text;
  area.style.cssText = "position:fixed;opacity:0";
  document.body.append(area);
  area.select();
  let done = false;
  try { done = document.execCommand("copy"); } catch { /* it's said on the button */ }
  area.remove();
  return done;
}

function actions(issue) {
  const act = (label, title, onclick) => el("button", {
    class: "act", title,
    // The row opens the Issue on a click: a button in it does only its own.
    onclick: (e) => { e.stopPropagation(); onclick(); },
  }, label);
  return el("div", { class: "acts" },
    S.pick ? act("Pick", "Give this Issue to the waiting Agent", () => yap.send({ pick: issue.number })) : null,
    act("Reference", "Add it to the prompt bar", () => yap.reference(issue.reference)),
    act("Open in browser", issue.url, () => yap.send({ browse: issue.number })),
    copyLink(issue.url));
}

/** A button copying `url`, saying whether it could. */
function copyLink(url) {
  return el("button", {
    class: "act", title: url,
    onclick: async (e) => {
      // A row opens its Issue on a click: a button in it does only its own.
      e.stopPropagation();
      const button = e.currentTarget;
      button.textContent = (await copyText(url)) ? "Copied" : "Couldn't copy";
      setTimeout(() => { button.textContent = "Copy link"; }, 1500);
    },
  }, "Copy link");
}

/** What the Card offers where the Forge can't be asked: signing in, installing, and asking again. */
function offers(view) {
  if (!["missing", "signed out", "unknown host"].includes(view.status)) return null;
  const act = (label, onclick) => el("button", { class: "act", onclick }, label);
  return [
    (view.pages ?? []).map((page) => el("p", {}, page, " ", copyLink(page))),
    el("div", { class: "offers" },
      (view.signIn ?? []).map(({ forge, label }) => act(label, () => yap.send({ signIn: forge }))),
      (view.install ?? []).map(({ forge, label }) => act(label, () => yap.send({ install: forge }))),
      act("Ask again", () => yap.send({ refresh: {} }))),
  ];
}

/** The Issues listed that Find leaves. */
function found() {
  const words = dom.query.value.trim().toLowerCase();
  return (S.view?.issues ?? []).filter((i) => !words || `${i.numberText} ${i.title}`.toLowerCase().includes(words));
}

function paintList() {
  const issues = found();
  const rows = issues.map((issue) => el("div", { class: "row", tabindex: "0", onclick: () => open(issue.number), onkeydown: (e) => { if (e.key === "Enter" && e.target === e.currentTarget) open(issue.number); } },
    el("span", { class: `dot ${issue.state}` }),
    el("div", { class: "main" }, el("div", { class: "title", title: issue.title }, issue.title), meta(issue)),
    actions(issue)));
  const { state, label } = S.view;
  const none = dom.query.value.trim() ? "No listed Issue matches." : `No ${state} Issues${label ? ` labelled ${label}` : ""}.`;
  dom.list.replaceChildren(...(rows.length ? rows : [el("div", { class: "none" }, none)]));
}

function paintDetail() {
  const issue = S.issue;
  if (!issue) { dom.detail.replaceChildren(el("div", { class: "none" }, "Reading the Issue…")); return; }
  if (issue.error) { dom.detail.replaceChildren(el("div", { class: "none" }, issue.error)); return; }
  const markdown = (text) => el("div", { class: "md", html: yap.markdown(text) });
  dom.detail.replaceChildren(
    el("div", { class: "head" }, el("div", { class: "heading" }, issue.title), meta(issue), actions(issue)),
    markdown(issue.body),
    ...(issue.thread.length ? [
      el("div", { class: "sect" }, issue.commentsText),
      el("div", { class: "comments" }, issue.thread.map((c) =>
        el("div", { class: "comment" }, el("div", { class: "c-head" }, c.header), markdown(c.body)))),
    ] : []));
}

function head() {
  const view = S.view;
  const ready = view?.status === "ready";
  // The switch stays while the Forge is asked, so the top bar doesn't jump.
  const listing = ready || view?.status === "loading";
  yap.setHead([
    S.opened != null && { kind: "nav", id: "back", label: "‹", title: "Back to the list (Esc)" },
    view?.repo && { kind: "pick", id: "repo", title: "Whose Issues to show", value: view.repo, options: S.repositories.map((r) => ({ value: r.id, label: r.name })) },
    listing && { kind: "switch", id: "state", value: view.state, options: [{ value: "open", label: "Open" }, { value: "closed", label: "Closed" }] },
    view?.label && { kind: "filter", id: "label", label: view.label, title: view.labelTitle, clear: "Every label" },
    { kind: "spacer" },
    ready && { kind: "note", label: view.count },
    { kind: "button", id: "refresh", label: "Refresh", title: "Ask the Forge again" },
  ].filter(Boolean));
}

/** Shows what applies: the opened Issue, the list, or why there's none. */
function paint() {
  const view = S.view;
  const ready = view?.status === "ready";
  const detail = S.opened != null;
  head();
  yap.setTitle(view?.title ?? "Issues");
  dom.find.hidden = dom.list.hidden = !ready || detail;
  dom.detail.hidden = !detail;
  dom.waiting.hidden = !S.pick;
  dom.state.hidden = ready || detail;
  if (detail) paintDetail();
  else if (ready) paintList();
  else if (view) {
    const title = view.status === "loading" || view.status === "none" || view.status === "failed" ? null : view.message;
    dom.state.replaceChildren(el("div", {},
      title ? el("h3", {}, title) : el("p", {}, view.message),
      view.detail ? el("p", {}, view.detail) : null,
      offers(view)));
  }
}

function open(number) {
  S.scroll = dom.list.scrollTop;
  S.opened = number;
  S.issue = null;
  yap.send({ open: number });
  paint();
  dom.detail.scrollTop = 0;
}

/** Back to the list, where you were. */
function back() {
  S.opened = S.issue = null;
  paint();
  dom.list.scrollTop = S.scroll;
}

/** Whether `a` and `b` list the same: one repository, Open or Closed, and label. */
const same = (a, b) => !!a && a.repo === b.repo && a.state === b.state && a.label === b.label;

function viewed(view) {
  const before = S.view;
  // While Refresh asks, what's there stays.
  if (view.status === "loading" && before?.status === "ready" && same(before, view)) return;
  if (!same(before, view)) {
    S.opened = S.issue = null;
    S.scroll = 0;
    if (before?.repo !== view.repo) dom.query.value = "";
  }
  // Without a list there's no Issue to keep open: the Card says why instead.
  if (view.status !== "ready" && view.status !== "loading") S.opened = S.issue = null;
  S.view = view;
  paint();
  if (!same(before, view)) dom.list.scrollTop = 0;
}

dom.query.addEventListener("input", () => { paintList(); dom.list.scrollTop = 0; });
dom.toast.addEventListener("click", () => { dom.toast.hidden = true; });

// Esc goes back. Keys with ⌘, Ctrl or Alt are left alone: they're yap's.
addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || e.metaKey || e.ctrlKey || e.altKey) return;
  if (S.opened != null) back();
  else if (e.target === dom.query && dom.query.value) { dom.query.value = ""; paintList(); }
  else if (e.target === dom.query) dom.query.blur();
  else return;
  e.preventDefault();
});

yap.register({
  open() { paint(); },
  /** ⌘F: Find, which narrows this list only. */
  find() {
    if (S.opened != null) back();
    dom.query.focus();
    dom.query.select();
  },
  head(id, value) {
    if (id === "back") back();
    else if (id === "repo") yap.send({ repo: value });
    else if (id === "state") yap.send({ state: value });
    else if (id === "label") narrow(null);
    else if (id === "refresh") {
      dom.toast.hidden = true;
      yap.send({ refresh: { open: S.opened } });
    }
  },
  receive(message) {
    if (!message || typeof message !== "object") return;
    if (message.repositories) { S.repositories = message.repositories; head(); }
    else if (message.view) viewed(message.view);
    else if (typeof message.pick === "boolean") { S.pick = message.pick; paint(); }
    else if (message.show != null) {
      S.opened = message.show;
      S.issue = null;
      paint();
    } else if (message.issue) {
      if (message.issue.repo !== S.view?.repo || message.issue.number !== S.opened) return;
      S.issue = message.issue;
      paint();
    } else if (typeof message.error === "string") {
      dom.toast.textContent = message.error;
      dom.toast.hidden = false;
    }
  },
});
