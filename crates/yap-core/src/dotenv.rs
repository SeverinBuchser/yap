//! Env files (#10), in plain dotenv: `KEY=value`, quotes, `export` and comments. Values aren't
//! expanded.

/// The variables `text` sets, in order, and the numbers of the lines that set none.
pub(crate) fn parse(text: &str) -> (Vec<(String, String)>, Vec<usize>) {
    let lines: Vec<&str> = text.strip_prefix('\u{feff}').unwrap_or(text).lines().collect();
    let (mut variables, mut bad) = (Vec::new(), Vec::new());
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim();
        if line.is_empty() || line.starts_with('#') {
            i += 1;
            continue;
        }
        match variable(line, &lines[i + 1..]) {
            Some((key, value, more)) => {
                variables.push((key, value));
                i += more;
            }
            None => bad.push(i + 1),
        }
        i += 1;
    }
    (variables, bad)
}

/// The variable `line` sets, and how many of the lines `after` it a quoted value goes on for.
fn variable(line: &str, after: &[&str]) -> Option<(String, String, usize)> {
    let line = line.strip_prefix("export").filter(|rest| rest.starts_with([' ', '\t'])).unwrap_or(line);
    let (key, value) = line.split_once('=')?;
    let (key, value) = (key.trim(), value.trim_start());
    if !is_name(key) {
        return None;
    }
    let Some(quote) = value.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
        // A comment needs a space before it: `#` may be part of a value.
        let end = value.find(" #").or_else(|| value.find("\t#")).unwrap_or(value.len());
        let value = if value.starts_with('#') { "" } else { value[..end].trim_end() };
        return Some((key.to_owned(), value.to_owned(), 0));
    };
    let mut text = value[1..].to_owned();
    for more in 0..=after.len() {
        if let Some((value, rest)) = quoted(&text, quote) {
            let rest = rest.trim();
            return (rest.is_empty() || rest.starts_with('#')).then(|| (key.to_owned(), value, more));
        }
        text.push('\n');
        text.push_str(after.get(more)?);
    }
    None
}

/// The value in `text` up to the `quote` that ends it, and what follows; `None` when nothing does.
/// Double quotes take `\n`, `\r`, `\t`, `\"`, `\\` and `\$`; single quotes take everything as it is.
fn quoted(text: &str, quote: char) -> Option<(String, &str)> {
    let mut value = String::new();
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            c if c == quote => return Some((value, &text[at + 1..])),
            '\\' if quote == '"' => match chars.next()?.1 {
                'n' => value.push('\n'),
                'r' => value.push('\r'),
                't' => value.push('\t'),
                c @ ('"' | '\\' | '$') => value.push(c),
                c => value.extend(['\\', c]),
            },
            c => value.push(c),
        }
    }
    None
}

/// Whether `name` can name an environment variable.
pub(crate) fn is_name(name: &str) -> bool {
    !name.starts_with(|c: char| c.is_ascii_digit())
        && !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
}
