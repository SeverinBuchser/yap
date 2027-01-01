//! GitLab, through `glab`.

use std::process::Command;

use serde::Deserialize;

use super::{
    Cli, Discussion, Forge, ForgeError, ForgeStatus, Install, Issue, IssueComment, IssueFilter, IssueState, LIMIT,
    Repository, account, label_option,
};

/// The `glab` adapter.
pub(super) struct Glab(pub(super) Cli);

/// `repository` as `--repo` takes it: its address, which names its server.
fn named(repository: &Repository) -> String {
    format!("https://{}/{}", repository.host, repository.slug)
}

/// An Issue as GitLab's API gives it, which `--output json` prints.
#[derive(Deserialize)]
struct GlabIssue {
    /// Its number in its project; `id` is its number on the whole server.
    iid: u64,
    title: String,
    state: String,
    #[serde(default)]
    labels: Vec<String>,
    #[serde(default)]
    assignees: Vec<Account>,
    #[serde(default)]
    user_notes_count: usize,
    web_url: String,
    /// `null` for an Issue without one.
    description: Option<String>,
    /// Only `issue view --comments` gives them.
    #[serde(default, alias = "Notes")]
    notes: Option<Vec<Note>>,
    #[serde(default)]
    author: Option<Account>,
    #[serde(default)]
    created_at: String,
}

#[derive(Deserialize)]
struct Account {
    username: String,
}

/// A comment, or what GitLab itself noted, such as a label added.
#[derive(Deserialize)]
struct Note {
    author: Account,
    body: String,
    created_at: String,
    #[serde(default)]
    system: bool,
}

impl GlabIssue {
    fn issue(&self) -> Issue {
        Issue {
            number: self.iid,
            title: self.title.clone(),
            state: if self.state == "closed" { IssueState::Closed } else { IssueState::Open },
            labels: self.labels.clone(),
            assignees: self.assignees.iter().map(|a| a.username.clone()).collect(),
            comments: self.user_notes_count,
            url: self.web_url.clone(),
        }
    }
}

impl Forge for Glab {
    fn key(&self) -> &'static str {
        "gitlab"
    }

    fn name(&self) -> &'static str {
        "GitLab"
    }

    fn status(&self, host: &str) -> Result<ForgeStatus, ForgeError> {
        // Without `--all`, glab reports only on the host of the folder it runs in.
        self.0.status(host, "gitlab.com", &["auth", "status", "--all"], self.name())
    }

    fn sign_in(&self, host: &str) -> String {
        self.0.sign_in(host)
    }

    fn install(&self) -> Install {
        self.0.install(|_| "glab", "https://gitlab.com/gitlab-org/cli#installation")
    }

    fn issues(&self, repository: &Repository, filter: &IssueFilter) -> Result<Vec<Issue>, ForgeError> {
        let (repo, limit) = (named(repository), LIMIT.to_string());
        let mut args = vec!["issue", "list", "--repo", &repo, "--per-page", &limit, "--output", "json"];
        // Open ones are what it lists unless told.
        if filter.state == IssueState::Closed {
            args.push("--closed");
        }
        let label = filter.label.as_deref().map(label_option);
        args.extend(label.as_deref());
        let issues: Vec<GlabIssue> = self.0.json(&args)?;
        Ok(issues.iter().map(GlabIssue::issue).collect())
    }

    fn issue(&self, repository: &Repository, number: u64) -> Result<(Issue, Discussion), ForgeError> {
        let (repo, number, limit) = (named(repository), number.to_string(), LIMIT.to_string());
        let mut args = vec!["issue", "view", &number, "--repo", &repo, "--output", "json"];
        args.extend(["--comments", "--per-page", &limit]);
        let viewed: GlabIssue = self.0.json(&args)?;
        let mut issue = viewed.issue();
        let mut comments: Vec<IssueComment> = viewed
            .notes
            .into_iter()
            .flatten()
            .filter(|note| !note.system)
            .map(|note| IssueComment { author: note.author.username, date: note.created_at, body: note.body })
            .collect();
        // GitLab gives the newest first unless asked otherwise. ISO 8601 sorts as text.
        comments.sort_by(|a, b| a.date.cmp(&b.date));
        issue.comments = issue.comments.max(comments.len());
        let said = Discussion {
            author: account(viewed.author.map(|a| a.username)),
            date: viewed.created_at,
            body: viewed.description.unwrap_or_default(),
            comments,
        };
        Ok((issue, said))
    }

    fn browse(&self, repository: &Repository, number: u64) -> Command {
        self.0.command(&["issue", "view", &number.to_string(), "--web", "--repo", &named(repository)])
    }
}
