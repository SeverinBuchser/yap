//! What a Program copies through its Terminal (OSC 52): how one on another machine, or behind a
//! server of its own as Claude Code's background Agents are, reaches your clipboard.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

/// The text a Program copies with OSC 52, `sequence` being what follows `52;`: the clipboards it's
/// for, a `;`, and the text in base64. `None` when it isn't for the clipboard (`c`, or none named),
/// holds no text, or asks to read the clipboard (`?`), which no Program may.
pub fn copied_text(sequence: &str) -> Option<String> {
    let (clipboards, encoded) = sequence.split_once(';')?;
    if !clipboards.is_empty() && !clipboards.contains('c') {
        return None;
    }
    let text = String::from_utf8(STANDARD.decode(encoded).ok()?).ok()?;
    (!text.is_empty()).then_some(text)
}
