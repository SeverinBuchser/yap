//! The page a Plugin's Card is loaded from (ADR 0009): yap builds it, the Plugin's own `index.html`
//! and `plugin.js` inside, with a policy that lets nothing out of it, and the script that makes the
//! interface.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use sha2::{Digest, Sha256};

use super::{Action, PluginSetting};

/// The interface the Plugin calls, the messages from yap, and the ⌘ shortcuts handed back to yap.
const BRIDGE: &str = include_str!("bridge.js");

/// yap's syntax highlighter, which yap's own page uses too: `yap.highlight` (ADR 0016).
const HIGHLIGHT: &str = include_str!("../../../../ui/js/highlight.js");

/// yap's Markdown renderer, which a Viewer uses too: `yap.markdown` (ADR 0022).
const MARKDOWN: &str = include_str!("../../../../ui/js/markdown.js");

/// The colours of what `yap.highlight` marks, as a Viewer shows them, from the Theme's `syntax`
/// colours that every Plugin's page gets as CSS variables.
const HIGHLIGHT_STYLE: &str = ".t-k{color:var(--yap-syntax-keyword)}.t-s{color:var(--yap-syntax-string)}\
.t-c{color:var(--yap-syntax-comment);font-style:italic}.t-n{color:var(--yap-syntax-number)}\
.t-t{color:var(--yap-syntax-type)}.t-a{color:var(--yap-syntax-attribute)}\
.t-h{color:var(--yap-syntax-heading);font-weight:bold}.t-p{color:var(--yap-syntax-meta)}";

/// yap's script in every Plugin's page: the highlighter and the Markdown renderer, each in a scope of
/// its own, then the bridge, which hands them to the Plugin as `yap.highlight` and `yap.markdown`.
/// It's the first script, so it also takes away what a policy can't stop.
static SCRIPT: LazyLock<String> = LazyLock::new(|| {
    let (highlighter, renderer) = (plain(HIGHLIGHT), plain(MARKDOWN));
    format!(
        "{{\nconst yapHighlight = (() => {{\n{highlighter}\nreturn {{ highlight, kindOf, escapeHtml, KIND_BY_EXTENSION }};\n}})();\n\
         const yapMarkdown = (({{ highlight, escapeHtml, KIND_BY_EXTENSION }}) => {{\n{renderer}\nreturn markdown;\n}})(yapHighlight);\n\
         {BRIDGE}}}\n"
    )
});

/// `module`, a module of yap's page, as part of a plain script: without its `import`s and `export`s.
fn plain(module: &str) -> String {
    let lines = module.lines().filter(|line| !line.starts_with("import "));
    lines.map(|line| line.strip_prefix("export ").unwrap_or(line)).collect::<Vec<_>>().join("\n")
}

/// A Plugin: its Frontend, and its Backend if it has one (ADR 0013).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plugin {
    /// Its name, which is its folder's.
    pub name: String,
    index_html: String,
    plugin_js: String,
    /// The program its Backend runs, and its arguments.
    backend: Option<Vec<String>>,
    /// The folder it was read from, which its Backend runs in: none for a Built-in Plugin yap carries.
    folder: Option<PathBuf>,
    builtin: bool,
    /// Whether its Card has yap's prompt bar under it (ADR 0016).
    prompt_bar: bool,
    /// The buttons it adds to other kinds of Card (ADR 0017).
    actions: Vec<Action>,
    /// The settings it declares (ADR 0020).
    settings: Vec<PluginSetting>,
}

impl Plugin {
    pub(super) fn new(name: String, index_html: String, plugin_js: String, backend: Option<Vec<String>>) -> Self {
        Self {
            name,
            index_html,
            plugin_js,
            backend,
            folder: None,
            builtin: false,
            prompt_bar: false,
            actions: Vec::new(),
            settings: Vec::new(),
        }
    }

    pub(super) fn with_prompt_bar(self, prompt_bar: bool) -> Self {
        Self { prompt_bar, ..self }
    }

    pub(super) fn with_actions(self, actions: Vec<Action>) -> Self {
        Self { actions, ..self }
    }

    pub(super) fn with_settings(self, settings: Vec<PluginSetting>) -> Self {
        Self { settings, ..self }
    }

    /// The settings it declares, which you set in the Settings Card (ADR 0020).
    pub fn settings(&self) -> &[PluginSetting] {
        &self.settings
    }

    /// The buttons it adds to the top bar of other kinds of Card (ADR 0017).
    pub fn actions(&self) -> &[Action] {
        &self.actions
    }

    /// Whether its Card has yap's prompt bar under it, which sends Prompts with the References the
    /// Plugin adds, and becomes a reply bar while a command waits on the Card (ADR 0016).
    pub fn has_prompt_bar(&self) -> bool {
        self.prompt_bar
    }

    pub(super) fn in_folder(self, folder: PathBuf) -> Self {
        Self { folder: Some(folder), ..self }
    }

    pub(super) fn built_in(self) -> Self {
        Self { builtin: true, ..self }
    }

    /// The program its Backend runs and its arguments, when it has a Backend.
    pub fn backend(&self) -> Option<&[String]> {
        self.backend.as_deref()
    }

    /// The folder its Backend runs in, when it has one on disk.
    pub(super) fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    /// Whether it ships with yap.
    pub fn is_builtin(&self) -> bool {
        self.builtin
    }

    /// Whether its Cards are saved with the Layout and come back with it: those of a Plugin with a
    /// Backend do, which needs no command behind its Card (ADR 0013).
    pub fn comes_back(&self) -> bool {
        self.backend.is_some()
    }

    pub(super) fn index_html(&self) -> &str {
        &self.index_html
    }

    pub(super) fn plugin_js(&self) -> &str {
        &self.plugin_js
    }

    /// The page for the Card's iframe (`srcdoc`), whose sandbox allows scripts and nothing else.
    ///
    /// Its policy blocks every kind of request: `default-src 'none'`, with inline styles and `data:`
    /// images and fonts allowed, and scripts only by their hash (a nonce would let `import()` reach
    /// the network). So only yap's script and the Plugin's `plugin.js` run; a script written into
    /// `index.html` doesn't. The policy and yap's script are the first thing in the page.
    pub fn page(&self) -> String {
        let script = escape_script(&self.plugin_js);
        let policy = format!(
            "default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:; script-src '{}' '{}'",
            hash(&SCRIPT),
            hash(&script)
        );
        let prelude = format!(
            "<meta http-equiv=\"Content-Security-Policy\" content=\"{policy}\"><script>{}</script><style>{HIGHLIGHT_STYLE}</style>",
            *SCRIPT
        );
        let script = format!("<script>{script}</script>");
        // First in the document, before any of the Plugin's markup whatever it holds: the HTML parser
        // puts a leading `<meta>` and `<script>` into the head it implies, so the policy is in force
        // before the Plugin's first tag, comment or `<head>` is read. Our doctype comes first too,
        // as a document without one is in quirks mode; the Plugin's own is then ignored.
        let page = format!("<!doctype html>{prelude}{}", self.index_html);
        match last_index_of(&page, "</body") {
            Some(at) => format!("{}{script}{}", &page[..at], &page[at..]),
            None => format!("{page}{script}"),
        }
    }
}

fn last_index_of(html: &str, tag: &str) -> Option<usize> {
    html.to_ascii_lowercase().rfind(tag)
}

/// `script` safe to put between `<script>` tags: it can't end them early.
fn escape_script(script: &str) -> String {
    let mut out = String::with_capacity(script.len());
    let lower = script.to_ascii_lowercase();
    let mut last = 0;
    for (at, _) in lower.match_indices("</script") {
        out.push_str(&script[last..at]);
        out.push_str("<\\/script");
        last = at + "</script".len();
    }
    out.push_str(&script[last..]);
    out
}

/// A script's hash as a policy names it: `sha256-` and its base 64.
fn hash(script: &str) -> String {
    format!("sha256-{}", base64(&Sha256::digest(script.as_bytes())))
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}
