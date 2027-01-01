// Markdown as HTML, enough for docs: headings, lists, tables, fences, quotes, links and images. It is
// shared: a Viewer's rendered view uses it, and the core puts it into every Plugin's page, after the
// highlighter, behind `yap.markdown` (ADR 0022). So it stands alone: no DOM, nothing but strings, its
// one `import` is the highlighter's, and every `import` and `export` starts a line, which the core
// takes away. Its output is safe as `innerHTML`: all of the source is escaped, and no tag has an
// `href`, a `src` or a handler.

import { KIND_BY_EXTENSION, highlight, escapeHtml } from "./highlight.js";

/** An image as a Viewer shows it: it has no `src`, which the Viewer fills in from `data-src`. Both
 *  are escaped already. */
const viewerImage = (alt, src) => `<img alt="${alt}" data-src="${src}">`;

/** `s`, one block's text, as HTML. `image(alt, src)` gives the HTML of an image. */
function inline(s, image) {
  return s.replaceAll("\0", "").split(/(`[^`]+`)/).map((part) => {
    if (/^`[^`]+`$/.test(part)) return `<code>${escapeHtml(part.slice(1, -1))}</code>`;
    // Each tag made from a link or image waits aside, as `\0n\0`, until the end, so no later rule
    // reads it or writes a tag into one of its attributes. `escapeHtml` has already turned quotes
    // into entities, so nothing of the source leaves its attribute either.
    const tags = [];
    const aside = (tag) => `\0${tags.push(tag) - 1}\0`;
    const link = (href) => aside(`<a data-href="${href}" title="${href}">`);
    return escapeHtml(part)
      .replace(/!\[([^\]]*)\]\(([^)\s\0]+)(?:\s+&quot;[^)]*&quot;)?\)/g, (_, alt, src) => aside(image(alt, src)))
      .replace(/\[([^\]]+)\]\(([^)\s\0]+)(?:\s+&quot;[^)]*&quot;)?\)/g, (_, label, href) => link(href) + label + aside("</a>"))
      .replace(/(^|[\s(])(https?:\/\/[^\s<)\0]+)/g, (_, before, url) => before + link(url) + aside(url) + aside("</a>"))
      .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
      .replace(/(^|[^\w*])\*([^*\n]+)\*/g, "$1<em>$2</em>")
      .replace(/(^|\W)_([^_\n]+)_(?=\W|$)/g, "$1<em>$2</em>")
      .replace(/~~([^~]+)~~/g, "<del>$1</del>")
      .replace(/\0(\d+)\0/g, (_, n) => tags[n]);
  }).join("");
}

/** `src` (Markdown) as HTML. Lines in `changed` (1-based) get `class="chg"` on their block, and
 *  `image(alt, src)`, given both escaped, says what an image becomes. */
export function markdown(src, changed = null, image = viewerImage) {
  const lines = src.split(/\r?\n/);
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
    if ((m = l.match(/^(#{1,6}) (.*)/))) { i++; out.push(`<h${m[1].length}${mark(start, i)}>${inline(m[2], image)}</h${m[1].length}>`); continue; }
    if (/^(?:---|\*\*\*|___)\s*$/.test(l)) { i++; out.push("<hr>"); continue; }
    if (l.startsWith("|") && /^\|?[\s:|-]+$/.test(lines[i + 1] || "")) {
      const cells = (r) => r.trim().replace(/^\||\|$/g, "").split("|").map((c) => inline(c.trim(), image));
      const head = cells(l), rows = [];
      for (i += 2; i < lines.length && lines[i].startsWith("|"); i++) rows.push(cells(lines[i]));
      out.push(`<table${mark(start, i)}><tr>${head.map((c) => `<th>${c}</th>`).join("")}</tr>${rows.map((r) => `<tr>${r.map((c) => `<td>${c}</td>`).join("")}</tr>`).join("")}</table>`);
      continue;
    }
    if (l.startsWith(">")) {
      const body = [];
      for (; i < lines.length && lines[i].startsWith(">"); i++) body.push(lines[i].replace(/^> ?/, ""));
      out.push(`<blockquote${mark(start, i)}>${markdown(body.join("\n"), null, image)}</blockquote>`);
      continue;
    }
    if ((m = l.match(/^\s*([-*+]|\d+\.) /))) {
      const ordered = /\d/.test(m[1]), items = [];
      for (; i < lines.length && (/^\s*([-*+]|\d+\.) /.test(lines[i]) || (/^\s{2,}\S/.test(lines[i]) && items.length)); i++) {
        if (/^\s*([-*+]|\d+\.) /.test(lines[i])) items.push(lines[i].replace(/^\s*([-*+]|\d+\.) /, ""));
        else items[items.length - 1] += " " + lines[i].trim();
      }
      const tag = ordered ? "ol" : "ul";
      out.push(`<${tag}${mark(start, i)}>${items.map((it) => `<li>${inline(it.replace(/^\[([ xX])\] /, (_, x) => (x === " " ? "☐ " : "☑ ")), image)}</li>`).join("")}</${tag}>`);
      continue;
    }
    const para = [];
    for (; i < lines.length && lines[i].trim() && !isBlock(lines[i]); i++) para.push(lines[i]);
    if (!para.length) { para.push(lines[i]); i++; }
    out.push(`<p${mark(start, i)}>${inline(para.join(" "), image)}</p>`);
  }
  return out.join("\n");
}
