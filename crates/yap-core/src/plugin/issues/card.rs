//! What the Backend sends its Card, each Issue ready to draw, with every text about it written:
//!
//! - `{"repositories": [{id, name}]}`, the repositories to pick from.
//! - `{"pick": true}`, when an Agent waits for you to pick an Issue, and `{"pick": false}` once it
//!   no longer does.
//! - `{"view": {repo, state, label, status, …}}`, what's shown, whole each time. `status` is
//!   `loading`, `ready` (with `issues`, `count` and `title`), `missing`, `signed out`, `unknown
//!   host`, `failed` or `none` (with a `message`, and `detail` where there's more to say). Where it
//!   can be fixed, also `signIn` and `install`, each the buttons as `[{forge, label}]`, and `pages`,
//!   the install pages of the missing CLIs yap can't install.
//! - `{"issue": {repo, number, …, openedBy, body, thread}}`, or with an `error`.
//! - `{"show": number}`, to open an Issue the input named.
//! - `{"error": …}`, for what else went wrong.

use chrono::{DateTime, Local};
use serde::Serialize;
use serde_json::{Value, json};

use super::forge::{Discussion, Forge, Issue, IssueState, LIMIT, Repository};

/// The `status` of a view: whether its Issues are listed, and if not, why.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Status {
    /// The Forge is being asked.
    Loading,
    /// The Issues are listed.
    Ready,
    /// The Forge's CLI isn't installed.
    Missing,
    /// The CLI has no account it can use for the host.
    #[serde(rename = "signed out")]
    SignedOut,
    /// No Forge's CLI knows the host.
    #[serde(rename = "unknown host")]
    UnknownHost,
    /// The CLI ran and failed.
    Failed,
    /// The Workspace has no repository on a server.
    #[serde(rename = "none")]
    NoRepository,
}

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

/// Where an Issue is: its Forge, and its repository there.
#[derive(Clone, Copy)]
pub(super) struct At<'a> {
    pub(super) forge: &'a dyn Forge,
    pub(super) repository: &'a Repository,
}

/// What names `issue`, without what's said in it.
fn named(issue: &Issue, at: At) -> Value {
    json!({
        "forge": at.forge.key(),
        "host": at.repository.host,
        "repo": at.repository.slug,
        "number": issue.number,
        "url": issue.url,
    })
}

/// The Reference to `issue`, as `yap.reference` takes it. It names the Issue and never carries its
/// body or comments, which strangers may have written (ADR 0022).
fn reference(issue: &Issue, at: At) -> Value {
    let (forge, slug) = (at.forge.name(), &at.repository.slug);
    let (number, title, url) = (issue.number, &issue.title, &issue.url);
    json!({
        "chip": format!("#{number} {title}"),
        "say": format!("{forge} issue #{number} in {slug}: \"{title}\", {url}"),
        "reply": { "data": named(issue, at) },
    })
}

/// What answers the Agent waiting for you to pick `issue`.
pub(super) fn picked(issue: &Issue, at: At) -> Value {
    let mut picked = named(issue, at);
    picked["title"] = json!(issue.title);
    picked
}

/// `issue` as the Card lists it.
pub(super) fn issue(issue: &Issue, at: At) -> Value {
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
        "reference": reference(issue, at),
    })
}

/// `issue` opened: as it's listed, with who opened it and when, its body and its comments.
pub(super) fn opened(listed: &Issue, discussion: &Discussion, at: At) -> Value {
    let mut opened = issue(listed, at);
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
