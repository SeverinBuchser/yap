// Syntax highlighting: one combined regex per language, each group a class (`t-k`, `t-s`, …). It is
// shared: yap's page imports it, and the core puts it into every Plugin's page, behind
// `yap.highlight` (ADR 0016). The Markdown renderer
// (`markdown.js`) follows it there. So it stands alone: no imports, no DOM, nothing but strings, and every
// `export` starts a line, which the core takes away.

export const KIND_BY_EXTENSION = {
  md: "md", markdown: "md", svg: "svg", html: "html", htm: "html", json: "json",
  png: "image", jpg: "image", jpeg: "image", gif: "image", webp: "image", bmp: "image", ico: "image",
  rs: "rust", toml: "toml", js: "js", mjs: "js", cjs: "js", ts: "js", tsx: "js", jsx: "js",
  py: "py", sh: "sh", zsh: "sh", bash: "sh", css: "css", yml: "yaml", yaml: "yaml", xml: "html",
};

/** The extension of `path`, in lower case: "" without one. */
export const extension = (path) => (path.includes(".") ? path.split(".").pop().toLowerCase() : "");

/** What kind of file `path` is, from its extension: "text" when yap has nothing special for it. */
export const kindOf = (path) => KIND_BY_EXTENSION[extension(path)] || "text";

/** `s` safe to put in HTML, attribute values included. */
export const escapeHtml = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

const STRING = /"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'/;
const RULES = {
  rust: [[/\/\/[^\n]*/, "c"], [/"(?:\\.|[^"\\])*"/, "s"], [/#!?\[[^\]\n]*\]/, "p"], [/\b(?:fn|let|mut|pub|struct|enum|impl|trait|use|const|static|match|if|else|return|for|in|while|loop|mod|crate|super|where|dyn|as|move|ref|self|Self|true|false|async|await|unsafe|type)\b/, "k"], [/\b\d[\d_]*(?:\.\d+)?\b/, "n"], [/\b[A-Z][A-Za-z0-9_]*\b/, "t"]],
  json: [[/"(?:\\.|[^"\\])*"(?=\s*:)/, "t"], [/"(?:\\.|[^"\\])*"/, "s"], [/\b(?:true|false|null)\b/, "k"], [/-?\b\d+(?:\.\d+)?(?:[eE][+-]?\d+)?\b/, "n"]],
  toml: [[/#[^\n]*/, "c"], [/^\s*\[[^\]\n]*\]/m, "k"], [/"(?:\\.|[^"\\])*"/, "s"], [/^[\w.-]+(?=\s*=)/m, "t"], [/\b\d[\d.]*\b/, "n"], [/\b(?:true|false)\b/, "k"]],
  html: [[/<!--[\s\S]*?-->/, "c"], [/<\/?[\w:-]+|\/?>/, "t"], [/[\w:-]+(?==)/, "a"], [/"[^"]*"|'[^']*'/, "s"]],
  md: [[/^#{1,6} [^\n]*/m, "h"], [/^```[^\n]*/m, "c"], [/`[^`\n]+`/, "s"], [/\*\*[^*\n]+\*\*/, "k"], [/^\s*(?:[-*]|\d+\.)(?= )/m, "a"], [/!?\[[^\]\n]+\]\([^)\n]+\)/, "t"], [/^\|.*$/m, "p"]],
  js: [[/\/\/[^\n]*|\/\*[\s\S]*?\*\//, "c"], [/`(?:\\.|[^`\\])*`/, "s"], [STRING, "s"], [/\b(?:const|let|var|function|return|if|else|for|while|of|in|new|class|extends|import|export|from|default|async|await|try|catch|finally|throw|typeof|instanceof|this|null|undefined|true|false|interface|type)\b/, "k"], [/\b\d[\d_]*(?:\.\d+)?\b/, "n"], [/\b[A-Z][A-Za-z0-9_]*\b/, "t"]],
  py: [[/#[^\n]*/, "c"], [/"""[\s\S]*?"""|'''[\s\S]*?'''/, "s"], [STRING, "s"], [/\b(?:def|class|return|if|elif|else|for|while|in|import|from|as|with|try|except|finally|raise|lambda|yield|pass|None|True|False|and|or|not|is|async|await)\b/, "k"], [/\b\d[\d_]*(?:\.\d+)?\b/, "n"], [/@\w+/, "p"]],
  sh: [[/#[^\n]*/, "c"], [STRING, "s"], [/\$\{?\w+\}?/, "t"], [/\b(?:if|then|else|elif|fi|for|while|do|done|case|esac|function|return|export|local|in)\b/, "k"]],
  css: [[/\/\*[\s\S]*?\*\//, "c"], [STRING, "s"], [/[\w-]+(?=\s*:[^;{}]*[;}])/, "a"], [/#[0-9a-fA-F]{3,8}\b|\b\d+(?:\.\d+)?(?:px|em|rem|%|s|ms|vh|vw)?\b/, "n"], [/@[\w-]+/, "k"]],
  yaml: [[/#[^\n]*/, "c"], [STRING, "s"], [/^\s*[\w.-]+(?=:)/m, "t"], [/\b(?:true|false|null|yes|no)\b/, "k"], [/\b\d[\d.]*\b/, "n"]],
};
RULES.svg = RULES.html;
const COMBINED = {};

/** `src` as HTML with the tokens of `lang` (a kind, as `kindOf` names it) wrapped in
 *  `<span class="t-…">`. A language yap doesn't know gives the text, escaped. */
export function highlight(src, lang) {
  const rules = RULES[lang];
  if (!rules) return escapeHtml(src);
  const rx = (COMBINED[lang] ||= new RegExp(rules.map(([r]) => `(${r.source})`).join("|"), "gm"));
  let out = "", last = 0;
  src.replace(rx, (match, ...groups) => {
    const at = groups[rules.length];
    const i = groups.findIndex((g, j) => j < rules.length && g !== undefined);
    out += escapeHtml(src.slice(last, at)) + `<span class="t-${rules[i][1]}">${escapeHtml(match)}</span>`;
    last = at + match.length;
    return match;
  });
  return out + escapeHtml(src.slice(last));
}
