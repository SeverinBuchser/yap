//! JSON as people write it by hand: with comments and trailing commas, as in VS Code's settings.

use serde_json::{Map, Value};

/// The object `text` holds, or what's wrong with it, with the line it's on.
pub(crate) fn parse_object(text: &str) -> Result<Map<String, Value>, String> {
    match serde_json::from_slice(&plain(text)) {
        Ok(Value::Object(object)) => Ok(object),
        Ok(_) => Err("it isn't a JSON object".to_owned()),
        Err(e) => Err(format!("it isn't valid JSON: {e}")),
    }
}

/// `text` as plain JSON: comments and trailing commas turned into spaces, so every line and column
/// stays where it was.
fn plain(text: &str) -> Vec<u8> {
    let bytes = text.strip_prefix('\u{feff}').unwrap_or(text).as_bytes();
    let mut out = bytes.to_vec();
    // The last comma with nothing but spaces and comments after it.
    let mut comma = None;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                comma = None;
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    i += if bytes[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    out[i] = b' ';
                    i += 1;
                }
                continue;
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                let rest = &bytes[i + 2..];
                let length = rest.windows(2).position(|w| w == b"*/").map_or(rest.len(), |at| at + 2) + 2;
                for byte in &mut out[i..i + length] {
                    if *byte != b'\n' {
                        *byte = b' ';
                    }
                }
                i += length;
                continue;
            }
            b',' => comma = Some(i),
            b']' | b'}' => {
                if let Some(at) = comma.take() {
                    out[at] = b' ';
                }
            }
            b if b.is_ascii_whitespace() => {}
            _ => comma = None,
        }
        i += 1;
    }
    out
}
