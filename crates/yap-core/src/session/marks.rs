//! The marks a Program leaves in its output for the terminal: shell integration's prompt and
//! command marks (OSC 133, ADR 0003), the shell's answers to yap's send key and the environments
//! it loaded (ADR 0019), Agent state reports (OSC 7501, ADR 0006), and whether the Program takes
//! bracketed paste. The scanner reads them as the output streams, in chunks that may split a
//! sequence anywhere.

use crate::agent::{self, AgentReport};

/// The OSC yap's shell integration answers the send key with. A number of yap's own, so no other
/// terminal or Program gives it a meaning.
pub(crate) const ANSWER_OSC: &str = "6973";

/// The longest OSC the scanner keeps: OSC 7501's limit for a whole report. Longer ones (a picture
/// sent inline, say) are skipped.
const MAX_OSC: usize = 4096;

/// The longest CSI the scanner keeps: mode changes are short.
const MAX_CSI: usize = 64;

/// One mark found in a Program's output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Mark {
    /// The shell shows its prompt (OSC 133 A).
    Prompt,
    /// The shell started a command, with its command line when the integration sent it (OSC 133 C).
    Command(Option<String>),
    /// You were typing when yap pressed the send key, so the shell left your line alone.
    Typing,
    /// The shell put the command on its line and waits for Enter (bash, which can't run it itself).
    Ready,
    /// The shell loaded reload `0` of the Workspace's environment (ADR 0019).
    Environment(u64),
    /// A Program asks whether the terminal takes OSC 7501 reports.
    AgentStateQuery,
    /// A Program reports its Agent state (OSC 7501); `None` clears it.
    AgentState(Option<AgentReport>),
    /// The Program turned bracketed paste on or off.
    BracketedPaste(bool),
}

#[derive(Debug, Default)]
enum Scan {
    #[default]
    Text,
    Escape,
    Osc(Vec<u8>),
    /// An ESC inside an OSC: `\` ends it, anything else aborts it.
    OscEscape(Vec<u8>),
    Csi(Vec<u8>),
    /// A sequence too long to keep, skipped up to its end.
    SkipOsc,
    SkipOscEscape,
}

/// Finds marks in output that arrives in chunks.
#[derive(Debug, Default)]
pub(crate) struct Scanner {
    scan: Scan,
}

impl Scanner {
    /// The marks completed in `bytes`, in order. Sequences split across chunks complete in a later
    /// call.
    pub(crate) fn scan(&mut self, bytes: &[u8]) -> Vec<Mark> {
        let mut marks = Vec::new();
        for &byte in bytes {
            self.scan = match (std::mem::take(&mut self.scan), byte) {
                (Scan::Text, 0x1b) => Scan::Escape,
                (Scan::Text, _) => Scan::Text,
                (Scan::Escape, b']') => Scan::Osc(Vec::new()),
                (Scan::Escape, b'[') => Scan::Csi(Vec::new()),
                (Scan::Escape, 0x1b) => Scan::Escape,
                (Scan::Escape, _) => Scan::Text,
                (Scan::Osc(body), 0x07) => {
                    marks.extend(osc(&body));
                    Scan::Text
                }
                (Scan::Osc(body), 0x1b) => Scan::OscEscape(body),
                (Scan::Osc(mut body), _) => {
                    if body.len() >= MAX_OSC {
                        Scan::SkipOsc
                    } else {
                        body.push(byte);
                        Scan::Osc(body)
                    }
                }
                (Scan::OscEscape(body), b'\\') => {
                    marks.extend(osc(&body));
                    Scan::Text
                }
                // An ESC that doesn't end the OSC starts another sequence.
                (Scan::OscEscape(_), b']') => Scan::Osc(Vec::new()),
                (Scan::OscEscape(_), b'[') => Scan::Csi(Vec::new()),
                (Scan::OscEscape(_), _) => Scan::Text,
                (Scan::SkipOsc, 0x07) => Scan::Text,
                (Scan::SkipOsc, 0x1b) => Scan::SkipOscEscape,
                (Scan::SkipOsc, _) => Scan::SkipOsc,
                (Scan::SkipOscEscape, _) => Scan::Text,
                (Scan::Csi(mut body), 0x40..=0x7e) => {
                    body.push(byte);
                    marks.extend(csi(&body));
                    Scan::Text
                }
                (Scan::Csi(mut body), 0x20..=0x3f) if body.len() < MAX_CSI => {
                    body.push(byte);
                    Scan::Csi(body)
                }
                (Scan::Csi(_), 0x1b) => Scan::Escape,
                (Scan::Csi(_), _) => Scan::Text,
            };
        }
        marks
    }
}

/// The mark an OSC's body (between `ESC ]` and its end) carries, if it's one yap reads.
fn osc(body: &[u8]) -> Option<Mark> {
    let body = std::str::from_utf8(body).ok()?;
    let (number, rest) = body.split_once(';').unwrap_or((body, ""));
    match number {
        "133" => match rest.split(';').next()? {
            "A" => Some(Mark::Prompt),
            // `cmdline=` is the last field, and the command line may hold `;` itself.
            "C" => Some(Mark::Command(rest.split_once(";cmdline=").map(|(_, line)| line.to_owned()))),
            _ => None,
        },
        ANSWER_OSC => match rest {
            "typing" => Some(Mark::Typing),
            "ready" => Some(Mark::Ready),
            _ => rest.strip_prefix("env;")?.parse().ok().map(Mark::Environment),
        },
        agent::OSC => {
            if rest.trim() == "?" {
                return Some(Mark::AgentStateQuery);
            }
            agent::parse_report(rest).map(Mark::AgentState)
        }
        _ => None,
    }
}

/// The mark a CSI's body (after `ESC [`, its final byte included) carries: only bracketed paste's
/// mode changes, alone or among others (`?1049;2004h`).
fn csi(body: &[u8]) -> Option<Mark> {
    let (&last, params) = body.split_last()?;
    let params = std::str::from_utf8(params.strip_prefix(b"?")?).ok()?;
    if !params.split(';').any(|p| p == "2004") {
        return None;
    }
    match last {
        b'h' => Some(Mark::BracketedPaste(true)),
        b'l' => Some(Mark::BracketedPaste(false)),
        _ => None,
    }
}
