// How a Viewer shows a file: its kind, its modes, and the rendered, source and Change views.
// Nothing here runs content from a file: Markdown is escaped, SVG and images go through <img>, and
// HTML through an iframe that may not run scripts.

import { h, esc, dir } from "./dom.js";
import { KIND_BY_EXTENSION, extension, kindOf, highlight } from "./highlight.js";

const IMAGE_TYPE = { png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif", webp: "image/webp", bmp: "image/bmp", ico: "image/x-icon", svg: "image/svg+xml" };
const ICON = { md: "📝", svg: "🖼", image: "🖼", html: "🌐", json: "{}", rust: "🦀", toml: "⚙", js: "📜", py: "🐍", sh: "$", css: "🎨", yaml: "⚙" };
const VISUAL_NAME = { md: "Preview", svg: "Picture", html: "Page", json: "Tree", image: "Picture" };

export { kindOf };

/** The icon of a file kind. */
export const icon = (kind) => h("span", { class: "icon" }, ICON[kind] || "📄");

/** The modes a Viewer offers for `file`: `[key, label]`, in the order of the mode switch. */
export function modesFor(file) {
  const kind = kindOf(file.path);
  if (file.binary && kind !== "image") return [["code", "Binary"]];
  const modes = [];
  if (VISUAL_NAME[kind]) modes.push(["visual", VISUAL_NAME[kind]]);
  if (kind !== "image") modes.push(["code", "Source"]);
  if (file.change && kind !== "image") modes.push(["diff", "Changes"]);
  return modes;
}

/** The mode a Viewer opens `file` in: the rendered view when it has one, else its Change for a
 *  changed file, else the source. */
export function defaultMode(file) {
  const keys = modesFor(file).map(([k]) => k);
  if (keys.includes("visual")) return "visual";
  return keys.includes("diff") ? "diff" : keys[0];
}

// ---------- Markdown: enough for docs (headings, lists, tables, fences, quotes, links, images) ----------
function inline(s) {
  return s.split(/(`[^`]+`)/).map((part) => {
    if (/^`[^`]+`$/.test(part)) return `<code>${esc(part.slice(1, -1))}</code>`;
    // `esc` has already turned quotes into entities, so link targets can't leave their attribute.
    return esc(part)
      .replace(/!\[([^\]]*)\]\(([^)\s]+)(?:\s+&quot;[^)]*&quot;)?\)/g, '<img alt="$1" data-src="$2">')
      .replace(/\[([^\]]+)\]\(([^)\s]+)(?:\s+&quot;[^)]*&quot;)?\)/g, '<a data-href="$2" title="$2">$1</a>')
      .replace(/(^|[\s(])(https?:\/\/[^\s<)]+)/g, '$1<a data-href="$2" title="$2">$2</a>')
      .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
      .replace(/(^|[^\w*])\*([^*\n]+)\*/g, "$1<em>$2</em>")
      .replace(/(^|\W)_([^_\n]+)_(?=\W|$)/g, "$1<em>$2</em>")
      .replace(/~~([^~]+)~~/g, "<del>$1</del>");
  }).join("");
}

/** `src` (Markdown) as HTML. Lines in `changed` (1-based) get `class="chg"` on their block. */
export function markdown(src, changed = null) {
  const lines = src.split("\n");
  const out = [];
  let i = 0;
  const mark = (from, to) => (changed && [...Array(to - from).keys()].some((k) => changed.has(from + k + 1)) ? ' class="chg"' : "");
  const isBlock = (l) => /^(#{1,6} |```|>|\s*([-*+]|\d+\.) |\||---\s*$)/.test(l);
  while (i < lines.length) {
    const l = lines[i], start = i;
    if (!l.trim()) { i++; continue; }
    if (l.startsWith("```")) {
      const lang = l.slice(3).trim(), body = [];
      for (i++; i < lines.length && !lines[i].startsWith("```"); i++) body.push(lines[i]);
      i++;
      out.push(`<pre${mark(start, i)}><code>${highlight(body.join("\n"), KIND_BY_EXTENSION[lang] || lang)}</code></pre>`);
      continue;
    }
    let m;
    if ((m = l.match(/^(#{1,6}) (.*)/))) { i++; out.push(`<h${m[1].length}${mark(start, i)}>${inline(m[2])}</h${m[1].length}>`); continue; }
    if (/^(?:---|\*\*\*|___)\s*$/.test(l)) { i++; out.push("<hr>"); continue; }
    if (l.startsWith("|") && /^\|?[\s:|-]+$/.test(lines[i + 1] || "")) {
      const cells = (r) => r.trim().replace(/^\||\|$/g, "").split("|").map((c) => inline(c.trim()));
      const head = cells(l), rows = [];
      for (i += 2; i < lines.length && lines[i].startsWith("|"); i++) rows.push(cells(lines[i]));
      out.push(`<table${mark(start, i)}><tr>${head.map((c) => `<th>${c}</th>`).join("")}</tr>${rows.map((r) => `<tr>${r.map((c) => `<td>${c}</td>`).join("")}</tr>`).join("")}</table>`);
      continue;
    }
    if (l.startsWith(">")) {
      const body = [];
      for (; i < lines.length && lines[i].startsWith(">"); i++) body.push(lines[i].replace(/^> ?/, ""));
      out.push(`<blockquote${mark(start, i)}>${markdown(body.join("\n"))}</blockquote>`);
      continue;
    }
    if ((m = l.match(/^\s*([-*+]|\d+\.) /))) {
      const ordered = /\d/.test(m[1]), items = [];
      for (; i < lines.length && (/^\s*([-*+]|\d+\.) /.test(lines[i]) || (/^\s{2,}\S/.test(lines[i]) && items.length)); i++) {
        if (/^\s*([-*+]|\d+\.) /.test(lines[i])) items.push(lines[i].replace(/^\s*([-*+]|\d+\.) /, ""));
        else items[items.length - 1] += " " + lines[i].trim();
      }
      const tag = ordered ? "ol" : "ul";
      out.push(`<${tag}${mark(start, i)}>${items.map((it) => `<li>${inline(it.replace(/^\[([ xX])\] /, (_, x) => (x === " " ? "☐ " : "☑ ")))}</li>`).join("")}</${tag}>`);
      continue;
    }
    const para = [];
    for (; i < lines.length && lines[i].trim() && !isBlock(lines[i]); i++) para.push(lines[i]);
    if (!para.length) { para.push(lines[i]); i++; }
    out.push(`<p${mark(start, i)}>${inline(para.join(" "))}</p>`);
  }
  return out.join("\n");
}

/** Where a link or image in the Markdown file at `from` points: `{ path }` for a file, from the
 *  root of the same Place (it may lead out of it), `{ url }` for anything else. */
export function linkTarget(from, href) {
  if (/^[a-z][a-z0-9+.-]*:/i.test(href) || href.startsWith("//")) return { url: href };
  if (href.startsWith("#")) return { anchor: href.slice(1) };
  const parts = (href.startsWith("/") ? href.slice(1) : `${dir(from)}/${href}`).split("#")[0].split("/");
  const path = [];
  for (const part of parts) {
    if (part === ".." && path.length && path.at(-1) !== "..") path.pop();
    else if (part && part !== ".") path.push(decodeURIComponent(part));
  }
  return { path: path.join("/") };
}

function jsonTree(value, key) {
  const label = key != null ? h("span", { class: "k" }, JSON.stringify(key), ": ") : "";
  if (value && typeof value === "object") {
    const entries = Array.isArray(value) ? value.map((x, i) => [i, x]) : Object.entries(value);
    const node = h("details", { open: true }, h("summary", {}, label, Array.isArray(value) ? `[ ${value.length} items ]` : `{ ${entries.length} keys }`));
    for (const [k, v] of entries) node.append(jsonTree(v, Array.isArray(value) ? null : k));
    return node;
  }
  const cls = typeof value === "string" ? "v-s" : typeof value === "number" ? "v-n" : "v-b";
  return h("div", { class: "row" }, label, h("span", { class: cls }, JSON.stringify(value)));
}

// ---------- views ----------

/** An object URL for `bytes` as an image of `path`'s type. The caller revokes it. */
export const imageUrl = (bytes, path) => URL.createObjectURL(new Blob([bytes], { type: IMAGE_TYPE[extension(path)] || "application/octet-stream" }));

/** The rendered view of `file`. `urls` collects object URLs to revoke when the view goes away. */
export function visualView(file, urls) {
  const kind = kindOf(file.path);
  if (kind === "md") return h("div", { class: "viz" }, h("div", { class: "md", html: markdown(file.text, file.change ? changedLines(file) : null) }));
  if (kind === "svg" || kind === "image") {
    const url = imageUrl(file.bytes, file.path);
    urls.push(url);
    const img = h("img", { src: url, alt: file.path });
    const meta = h("div", { class: "meta" }, `${kind === "svg" ? "SVG" : extension(file.path).toUpperCase()} · ${sizeText(file.bytes.length)}`);
    img.onload = () => (meta.textContent += ` · ${img.naturalWidth}×${img.naturalHeight}`);
    img.onerror = () => (meta.textContent = "Can't show this picture");
    return h("div", { class: "viz" }, h("div", { class: "viz-center" }, h("div", { class: "checker" }, img), meta));
  }
  // `sandbox` with no permissions: no scripts, no forms, and an origin of its own.
  if (kind === "html") return h("iframe", { class: "html", sandbox: "", srcdoc: file.text });
  if (kind === "json") {
    try {
      return h("div", { class: "viz" }, h("div", { class: "json" }, jsonTree(JSON.parse(file.text))));
    } catch (e) {
      return h("div", { class: "none" }, `Not valid JSON: ${e.message}`);
    }
  }
  return h("div", { class: "none" }, "No rendered view for this kind of file");
}

/** The source of `file`, highlighted, with line numbers. */
export function codeView(file) {
  if (file.binary) return h("div", { class: "none" }, `A binary file · ${sizeText(file.bytes.length)}`);
  const text = file.text;
  const lines = text.split("\n");
  if (text.endsWith("\n")) lines.pop();
  const gutter = h("pre", { class: "gut" }, lines.map((_, i) => i + 1).join("\n"));
  const source = h("pre", { class: "hl", html: highlight(text, kindOf(file.path)) });
  return h("div", { class: "code" }, gutter, h("div", { class: "layer" }, source));
}

/** The Change of `file`: changed lines with three lines around them, the rest folded. */
export function diffView(file) {
  const lines = diffLines(file.originalText, file.text);
  if (!lines) return h("div", { class: "none" }, "Too many changed lines to show here");
  const keep = lines.map((_, i) => lines.slice(Math.max(0, i - 3), i + 4).some((y) => y.t !== " "));
  const body = h("tbody");
  let folded = false;
  lines.forEach((line, i) => {
    if (!keep[i]) {
      if (!folded) body.append(h("tr", { class: "hunk" }, h("td", { colspan: 4 }, "⋯")));
      folded = true;
      return;
    }
    folded = false;
    body.append(h("tr", { class: line.t === "+" ? "add" : line.t === "-" ? "del" : "" },
      h("td", { class: "n" }, line.a ?? ""), h("td", { class: "n" }, line.b ?? ""), h("td", { class: "sg" }, line.t),
      h("td", { html: highlight(line.text, kindOf(file.path)) || " " })));
  });
  if (!lines.some((l) => l.t !== " ")) return h("div", { class: "none" }, "No changes since the last commit");
  return h("div", { class: "diff" }, h("table", {}, body));
}

/** How many lines `file` adds and removes against its last commit, or null when too big to tell. */
export function changeStats(file) {
  if (!file.change || file.binary) return null;
  const lines = diffLines(file.originalText, file.text);
  if (!lines) return null;
  return { added: lines.filter((l) => l.t === "+").length, removed: lines.filter((l) => l.t === "-").length };
}

/** The 1-based line numbers `file` added or changed. */
function changedLines(file) {
  return new Set((diffLines(file.originalText, file.text) || []).filter((l) => l.t === "+").map((l) => l.b));
}

/** The largest table the line diff fills (old lines × new lines in the changed middle): beyond it
 *  a diff takes too long and too much memory to show while typing. */
const MAX_DIFF_CELLS = 4_000_000;

/** A line diff of `a` and `b`: `[{ t: " " | "+" | "-", a, b, text }]` with 1-based line numbers,
 *  or null when the changed middle is too big. The common start and end are cut off first, so a
 *  local edit in a long file stays cheap. */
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

const sizeText = (n) => (n < 1024 ? `${n} bytes` : n < 1024 * 1024 ? `${Math.round(n / 1024)} KB` : `${(n / 1024 / 1024).toFixed(1)} MB`);
