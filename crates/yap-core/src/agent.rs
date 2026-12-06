//! Agents and their Agent state, as they report it through OSC 7501, the Program Status Protocol
//! (ADR 0006): the reports' format, and the Agents and shells yap knows by name.

/// The OSC number of the Program Status Protocol.
pub(crate) const OSC: &str = "7501";

/// What yap answers a Program that asks whether the terminal takes OSC 7501 reports: that it
/// does, with the default states and kinds.
pub(crate) const QUERY_ANSWER: &[u8] = b"\x1b]7501;?\x1b\\";

/// The Agent a Prompt starts when none runs, until Settings choose another (#13).
pub const DEFAULT_AGENT: &str = "claude";

/// Agents yap knows by the name their process runs as, for when the shell integration can't say.
const KNOWN_AGENTS: &[&str] =
    &["claude", "codex", "gemini", "opencode", "aider", "amp", "cursor-agent", "goose", "crush"];

/// Shells yap knows by the name their process runs as.
const KNOWN_SHELLS: &[&str] = &["zsh", "bash", "fish", "sh", "dash", "ksh", "tcsh", "csh", "nu", "xonsh", "pwsh"];

/// Whether `name` is the name of an Agent yap knows.
pub(crate) fn is_agent(name: &str) -> bool {
    KNOWN_AGENTS.contains(&name)
}

/// Whether `name` is the name of a shell yap knows.
pub(crate) fn is_shell(name: &str) -> bool {
    KNOWN_SHELLS.contains(&name)
}

/// What an Agent is doing, in the words it reports (`GLOSSARY.md`, Agent state).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentState {
    /// Free, waiting for a Prompt.
    Idle,
    /// On its turn.
    Working,
    /// It needs you: a permission, a question, a sign-in, or a Reply.
    Blocked,
    /// Its turn ended; idle once you've seen it.
    Done,
    /// Its turn failed.
    Error,
}

impl AgentState {
    /// The state as the Agent reports it, and as the page names it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Working => "working",
            Self::Blocked => "blocked",
            Self::Done => "done",
            Self::Error => "error",
        }
    }

    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "idle" => Self::Idle,
            "working" => Self::Working,
            "blocked" => Self::Blocked,
            "done" => Self::Done,
            "error" => Self::Error,
            _ => return None,
        })
    }
}

/// One OSC 7501 report of an Agent's state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentReport {
    pub state: AgentState,
    /// What it's blocked on: `permission`, `question`, `auth`, or `reply` while it waits on a Card.
    pub kind: Option<String>,
    /// The Program that reported it (`claude-code`).
    pub app: Option<String>,
    /// One line saying what's going on, when it sent one.
    pub message: Option<String>,
}

/// The longest message kept, decoded, as OSC 7501 limits it.
const MAX_MESSAGE: usize = 2048;

/// The report in `pairs`, an OSC 7501 body after `7501;`: `Some(None)` clears the state, `None`
/// ignores the report. Only the root record counts: a report with an `id` is a child's.
pub(crate) fn parse_report(pairs: &str) -> Option<Option<AgentReport>> {
    let (mut state, mut kind, mut app, mut message, mut id) = (None, None, None, None, None);
    for pair in pairs.split(':') {
        let Some((key, value)) = pair.split_once('=') else { continue };
        let (key, value) = (key.trim(), value.trim());
        let legal = |c: char| c.is_ascii_alphanumeric() || "_.,+/=-".contains(c);
        if key.is_empty() || !key.bytes().all(|b| b.is_ascii_lowercase()) || !value.chars().all(legal) {
            continue;
        }
        match key {
            "state" => state = Some(value),
            "kind" => kind = Some(value),
            "app" => app = Some(value),
            "msg" => message = Some(value),
            "id" => id = Some(value),
            _ => {}
        }
    }
    if id.is_some() {
        return None;
    }
    let state = state?;
    if state == "clear" {
        return Some(None);
    }
    let state = AgentState::parse(state)?;
    let message = match message {
        // A message that doesn't decode, or holds control characters, discards the whole report.
        Some(encoded) => {
            let text = String::from_utf8(decode_base64(encoded)?).ok()?;
            if text.len() > MAX_MESSAGE || text.chars().any(char::is_control) {
                return None;
            }
            Some(text)
        }
        None => None,
    };
    let kind = kind.filter(|k| matches!(*k, "permission" | "question" | "auth")).map(str::to_owned);
    Some(Some(AgentReport { state, kind, app: app.map(str::to_owned), message }))
}

/// Standard base64, padding optional. `None` when `text` isn't base64.
fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() * 3 / 4);
    let (mut buffer, mut bits) = (0u32, 0);
    for c in text.trim_end_matches('=').bytes() {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Some(bytes)
}
