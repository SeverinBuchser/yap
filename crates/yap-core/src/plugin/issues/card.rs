//! What the Backend sends its Card, each Issue ready to draw, with every text about it written:
//!
//! - `{"repositories": [{id, name}]}`, the repositories to pick from.
//! - `{"view": {repo, state, label, status, …}}`, what's shown, whole each time. `status` is
//!   `loading`, `ready` (with `issues`, `count` and `title`), `missing`, `signed out`, `unknown
//!   host`, `failed` or `none` (with a `message`, and `detail` where there's more to say).
//! - `{"issue": {repo, number, …, openedBy, body, thread}}`, or with an `error`.
//! - `{"show": number}`, to open an Issue the input named.
//! - `{"error": …}`, for what else went wrong.

use chrono::{DateTime, Local};
use serde_json::{Value, json};

use super::forge::{Discussion, Issue, IssueState, LIMIT};

/// What the button and the filter of `label` say they narrow the list to.
pub(super) fn narrowed(label: &str) -> String {
    format!("Only Issues labelled {label}")
}

/// The date and time `iso` names, where you are: "2 Jan 2026, 10:00". As it is when it names none.
fn when(iso: &str) -> String {
    let written = |at: DateTime<_>| at.with_timezone(&Local).format("%-d %b %Y, %H:%M").to_string();
    DateTime::parse_from_rfc3339(iso).map_or_else(|_| iso.to_owned(), written)
}

/// `count` comments, as an Issue says it: `None` for none.
fn comments(count: usize) -> Option<String> {
    match count {
        0 => None,
        1 => Some("1 comment".to_owned()),
        more => Some(format!("{more} comments")),
    }
}

/// `issue` as the Card lists it.
pub(super) fn issue(issue: &Issue) -> Value {
    let labels: Vec<Value> = issue.labels.iter().map(|name| json!({ "name": name, "title": narrowed(name) })).collect();
    json!({
        "number": issue.number,
        "numberText": format!("#{}", issue.number),
        "title": issue.title,
        "state": issue.state.name(),
        "labels": labels,
        "assignee": (!issue.assignees.is_empty()).then(|| issue.assignees.join(", ")),
        "comments": issue.comments,
        "commentsText": comments(issue.comments),
        "url": issue.url,
    })
}

/// `issue` opened: as it's listed, with who opened it and when, its body and its comments.
pub(super) fn opened(listed: &Issue, discussion: &Discussion) -> Value {
    let mut opened = issue(listed);
    let thread: Vec<Value> = discussion
        .comments
        .iter()
        .map(|c| json!({ "header": format!("{} · {}", c.author, when(&c.date)), "body": c.body }))
        .collect();
    opened["openedBy"] = format!("opened by {} · {}", discussion.author, when(&discussion.date)).into();
    opened["body"] = json!(discussion.body);
    opened["thread"] = json!(thread);
    opened
}

/// How many Issues are listed, as the top bar says it: "7 open", or "100+ open" when there may be
/// more than were asked for.
pub(super) fn count(issues: &[Issue], state: IssueState) -> String {
    let more = if issues.len() >= LIMIT { "+" } else { "" };
    format!("{}{more} {}", issues.len(), state.name())
}
