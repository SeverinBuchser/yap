//! Actions (ADR 0017): buttons a Plugin adds to the top bar of another kind of Card, declared in its
//! `plugin.json`. Using one opens the Plugin's Card with an input yap fills in from the Card the
//! button is on, or, when the Action reuses, gives it to the Plugin's Card that's open. The Plugin
//! runs no code to draw them: yap draws them, with its own icons.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The most Actions a Plugin may declare.
const MAX_ACTIONS: usize = 8;

/// The longest an Action's icon name and tooltip are, in characters.
const MAX_ICON: usize = 32;
const MAX_TITLE: usize = 200;

/// An Action, as `plugin.json` declares it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    /// The kind of Card its button goes on.
    pub on: On,
    /// What must hold of that Card for the button to show.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<When>,
    /// One of yap's icons, by name; one yap doesn't know shows as a Plugin's.
    pub icon: String,
    /// Its tooltip, with the Card's slots filled in.
    pub title: String,
    /// The input the Plugin's Card gets, with the Card's slots filled in, in every string.
    #[serde(default)]
    pub input: Value,
    /// Whether it gives its input to the Plugin's Card that's open in the window, if one is, rather
    /// than opening another.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reuse: bool,
}

/// The kinds of Card an Action can go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum On {
    /// A Viewer: its slots are `{root}` (the Place its file is in), `{path}` (the file's path in
    /// it), `{name}` (the file's name) and `{badges}` (its Badges, as " [c] [fix]").
    Viewer,
}

impl On {
    /// The slots an Action on this kind of Card can use.
    fn slots(self) -> &'static [&'static str] {
        match self {
            Self::Viewer => &["root", "path", "name", "badges"],
        }
    }
}

/// What must hold of a Card for an Action's button to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum When {
    /// Its file is in git.
    Git,
}

/// Why `actions` aren't what a Plugin can declare, if they aren't: too many, an icon that isn't a
/// name, or a slot the kind of Card doesn't have.
pub(super) fn check(actions: &[Action]) -> Result<(), String> {
    if actions.len() > MAX_ACTIONS {
        return Err(format!("it declares {} `actions`, and {MAX_ACTIONS} is the most", actions.len()));
    }
    for action in actions {
        let icon = &action.icon;
        if icon.is_empty() || icon.len() > MAX_ICON || !icon.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
            return Err(format!("an Action's `icon` {icon:?} isn't the name of an icon"));
        }
        if action.title.chars().count() > MAX_TITLE {
            return Err(format!("an Action's `title` is longer than {MAX_TITLE} characters"));
        }
        let mut texts = vec![action.title.as_str()];
        strings(&action.input, &mut texts);
        for slot in texts.into_iter().flat_map(slots) {
            if !action.on.slots().contains(&slot) {
                return Err(format!("an Action names {{{slot}}}, which a Card it goes on doesn't have"));
            }
        }
    }
    Ok(())
}

/// Every string in `value`, its keys aside.
fn strings<'a>(value: &'a Value, out: &mut Vec<&'a str>) {
    match value {
        Value::String(s) => out.push(s),
        Value::Array(items) => items.iter().for_each(|v| strings(v, out)),
        Value::Object(fields) => fields.values().for_each(|v| strings(v, out)),
        _ => {}
    }
}

/// The slots `text` names: each `{word}` of lower-case letters.
fn slots(text: &str) -> impl Iterator<Item = &str> {
    text.split('{').skip(1).filter_map(|rest| {
        let word = rest.split_once('}')?.0;
        (!word.is_empty() && word.chars().all(|c| c.is_ascii_lowercase())).then_some(word)
    })
}
