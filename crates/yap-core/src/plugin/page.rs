//! The page a Plugin's Card is loaded from (ADR 0009): yap builds it, the Plugin's own `index.html`
//! and `plugin.js` inside, with a policy that lets nothing out of it, and the script that makes the
//! interface.

use sha2::{Digest, Sha256};

/// yap's script in every Plugin's page: the interface the Plugin calls, the messages from yap, and
/// the ⌘ shortcuts handed back to yap. It's the first script, so it also takes away what a policy
/// can't stop.
const BRIDGE: &str = include_str!("bridge.js");

/// A Plugin, read from its folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plugin {
    /// Its name, which is its folder's.
    pub name: String,
    index_html: String,
    plugin_js: String,
}

impl Plugin {
    pub(super) fn new(name: String, index_html: String, plugin_js: String) -> Self {
        Self { name, index_html, plugin_js }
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
            hash(BRIDGE),
            hash(&script)
        );
        let prelude =
            format!("<meta http-equiv=\"Content-Security-Policy\" content=\"{policy}\"><script>{BRIDGE}</script>");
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
