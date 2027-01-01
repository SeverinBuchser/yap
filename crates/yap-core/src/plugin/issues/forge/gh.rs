//! GitHub, through `gh`.

use std::process::Command;

use serde::Deserialize;

use super::{
    Cli, Discussion, Forge, ForgeError, ForgeStatus, Install, Issue, IssueComment, IssueFilter, IssueState, LIMIT,
    Repository, account, label_option,
};
use crate::plugin::package_manager::PackageManager;

/// The fields of an Issue in a list, as `--json` names them.
const LISTED: &str = "number,title,state,labels,assignees,comments,url";

/// Those, and what's said in it.
const VIEWED: &str = "number,title,state,labels,assignees,comments,url,body,author,createdAt";

/// The `gh` adapter.
pub(super) struct Gh(pub(super) Cli);

#[derive(Deserialize)]
struct GhIssue {
    number: u64,
    title: String,
    state: String,
    labels: Vec<Label>,
    assignees: Vec<Account>,
    comments: Vec<GhComment>,
    url: String,
    #[serde(default)]
    body: String,
    /// `null` for an account that's gone.
    #[serde(default)]
    author: Option<Account>,
    #[serde(default, rename = "createdAt")]
    created_at: String,
}

#[derive(Deserialize)]
struct Label {
    name: String,
}

#[derive(Deserialize)]
struct Account {
    login: String,
}

#[derive(Deserialize)]
struct GhComment {
    /// `null` for an account that's gone.
    author: Option<Account>,
    body: String,
    #[serde(rename = "createdAt")]
    created_at: String,
}

impl GhIssue {
    fn issue(&self) -> Issue {
        Issue {
            number: self.number,
            title: self.title.clone(),
            state: if self.state.eq_ignore_ascii_case("closed") { IssueState::Closed } else { IssueState::Open },
            labels: self.labels.iter().map(|l| l.name.clone()).collect(),
            assignees: self.assignees.iter().map(|a| a.login.clone()).collect(),
            comments: self.comments.len(),
            url: self.url.clone(),
        }
    }
}

/// `repository` as `--repo` takes it, its host with it.
fn named(repository: &Repository) -> String {
    format!("{}/{}", repository.host, repository.slug)
}

impl Forge for Gh {
    fn key(&self) -> &'static str {
        "github"
    }

    fn name(&self) -> &'static str {
        "GitHub"
    }

    fn status(&self, host: &str) -> Result<ForgeStatus, ForgeError> {
        self.0.status(host, "github.com", &["auth", "status"], self.name())
    }

    fn sign_in(&self, host: &str) -> String {
        self.0.sign_in(host)
    }

    fn install(&self) -> Install {
        let package = |manager| if manager == PackageManager::Pacman { "github-cli" } else { "gh" };
        self.0.install(package, "https://cli.github.com")
    }

    fn issues(&self, repository: &Repository, filter: &IssueFilter) -> Result<Vec<Issue>, ForgeError> {
        let (repo, limit) = (named(repository), LIMIT.to_string());
        let mut args = vec!["issue", "list", "--repo", &repo, "--state", filter.state.name()];
        args.extend(["--limit", &limit, "--json", LISTED]);
        let label = filter.label.as_deref().map(label_option);
        args.extend(label.as_deref());
        let issues: Vec<GhIssue> = self.0.json(&args)?;
        Ok(issues.iter().map(GhIssue::issue).collect())
    }

    fn issue(&self, repository: &Repository, number: u64) -> Result<(Issue, Discussion), ForgeError> {
        let (repo, number) = (named(repository), number.to_string());
        let viewed: GhIssue = self.0.json(&["issue", "view", &number, "--repo", &repo, "--json", VIEWED])?;
        let issue = viewed.issue();
        let comments = viewed.comments.into_iter().map(|c| IssueComment {
            author: account(c.author.map(|a| a.login)),
            date: c.created_at,
            body: c.body,
        });
        let said = Discussion {
            author: account(viewed.author.map(|a| a.login)),
            date: viewed.created_at,
            body: viewed.body,
            comments: comments.collect(),
        };
        Ok((issue, said))
    }

    fn browse(&self, repository: &Repository, number: u64) -> Command {
        self.0.command(&["issue", "view", &number.to_string(), "--web", "--repo", &named(repository)])
    }
}
