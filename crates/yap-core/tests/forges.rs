//! Seam A: the `gh` and `glab` adapters of the issues Plugin's Forges (ADR 0022), in-process, against
//! the fake CLIs in `tests/fixtures/issues`, which are all they find their CLIs in: what each claims,
//! the command lines it builds, and what it reads of their JSON.

use yap_core::{ForgeAccess, ForgeError, Install, Issue, IssueFilter, IssueState, Repository};

mod common;

use common::Folder;
use common::clis::Clis;

fn repository(host: &str, slug: &str) -> Repository {
    Repository { host: host.to_owned(), slug: slug.to_owned() }
}

fn filter(state: IssueState, label: Option<&str>) -> IssueFilter {
    IssueFilter { state, label: label.map(str::to_owned) }
}

#[test]
fn each_adapters_home_host_is_always_its_own() {
    let clis = Clis::both();

    for (key, host) in [("github", "github.com"), ("gitlab", "gitlab.com")] {
        let status = clis.status(key, host);

        assert!(status.claims, "{key}");
        assert!(matches!(status.access, ForgeAccess::SignedOut(_)), "{status:?}");
    }
}

#[test]
fn another_host_is_claimed_when_the_cli_is_signed_in_to_it() {
    let clis = Clis::both();
    clis.answer("glab-hosts", "git.acme.dev\n");

    let (gh, glab) = (clis.status("github", "git.acme.dev"), clis.status("gitlab", "git.acme.dev"));

    assert!(!gh.claims);
    assert_eq!((glab.claims, glab.access, glab.cli.as_str()), (true, ForgeAccess::SignedIn, "glab"));
}

#[test]
fn a_host_whose_account_no_longer_works_is_still_claimed_and_signed_out() {
    let clis = Clis::both();
    clis.answer("gh-failing", "git.acme.dev\n");

    let status = clis.status("github", "git.acme.dev");

    assert!(status.claims);
    assert!(matches!(status.access, ForgeAccess::SignedOut(said) if said.contains("token is invalid")));
}

#[test]
fn without_its_cli_an_adapter_is_missing_and_claims_only_its_home_host() {
    let clis = Clis::with(&[]);

    let (home, other) = (clis.status("github", "github.com"), clis.status("github", "git.acme.dev"));

    assert!(home.claims && !other.claims);
    assert!(matches!(home.access, ForgeAccess::Missing(why) if why.contains("gh, which keeps your sign-in")));
}

#[test]
fn the_repository_of_a_place_is_the_one_its_remote_names() {
    let cases = [
        ("git@github.com:octo/app.git", "github.com", "octo/app"),
        ("https://GitLab.com/acme/tools/api.git", "gitlab.com", "acme/tools/api"),
        ("ssh://git@git.acme.dev:2222/tools/shop.git", "git.acme.dev", "tools/shop"),
    ];
    for (remote, host, slug) in cases {
        let folder = Folder::repo(&[("a.txt", "a")]);
        folder.git(&["remote", "add", "origin", remote]);
        let clis = Clis::both();

        let named = clis.forge("github").repository(folder.path()).unwrap();

        assert_eq!(named, repository(host, slug), "{remote}");
        assert!(clis.calls().is_empty(), "{:?}", clis.calls());
    }
}

#[test]
fn a_place_without_a_remote_on_a_server_has_no_repository() {
    let folder = Folder::repo(&[("a.txt", "a")]);

    let named = Clis::both().forge("github").repository(folder.path());

    assert!(matches!(named, Err(ForgeError::NoRemote(_))), "{named:?}");
}

const GH_LIST: &str = r#"[
  {"number": 12, "title": "Login fails", "state": "OPEN", "url": "https://github.com/octo/app/issues/12",
   "labels": [{"id": "L1", "name": "bug", "color": "d73a4a"}], "assignees": [{"login": "mara", "name": "Mara"}],
   "comments": [{"author": {"login": "jo"}, "body": "Same here", "createdAt": "2026-01-02T10:00:00Z"}]}
]"#;

const GLAB_LIST: &str = r#"[
  {"iid": 7, "title": "Slow checkout", "state": "opened", "web_url": "https://gitlab.com/acme/tools/api/-/issues/7",
   "labels": ["payments"], "assignees": [{"username": "jonas"}, {"username": "mara"}], "user_notes_count": 3}
]"#;

#[test]
fn gh_is_asked_for_exactly_the_repository_and_its_issues_are_read() {
    let clis = Clis::both();
    clis.answer("gh-issues-open.json", GH_LIST);

    let issues = clis.forge("github").issues(&repository("github.com", "octo/app"), &filter(IssueState::Open, None));

    assert_eq!(
        issues.unwrap(),
        [Issue {
            number: 12,
            title: "Login fails".to_owned(),
            state: IssueState::Open,
            labels: vec!["bug".to_owned()],
            assignees: vec!["mara".to_owned()],
            comments: 1,
            url: "https://github.com/octo/app/issues/12".to_owned(),
        }]
    );
    let call = &clis.calls()[0];
    assert!(call.starts_with("gh issue list --repo github.com/octo/app --state open --limit 100 "), "{call}");
}

#[test]
fn glab_is_asked_for_exactly_the_repository_and_its_issues_are_read_in_the_same_shape() {
    let clis = Clis::both();
    clis.answer("glab-issues-open.json", GLAB_LIST);

    let api = repository("gitlab.com", "acme/tools/api");
    let issues = clis.forge("gitlab").issues(&api, &filter(IssueState::Open, None)).unwrap();

    assert_eq!(
        (issues[0].number, issues[0].comments, &issues[0].assignees[..]),
        (7, 3, &["jonas".to_owned(), "mara".to_owned()][..])
    );
    assert_eq!(clis.calls(), ["glab issue list --repo https://gitlab.com/acme/tools/api --per-page 100 --output json"]);
}

#[test]
fn closed_and_a_label_are_asked_for_in_each_clis_words() {
    let clis = Clis::both();
    let app = repository("one.dev", "octo/app");

    for key in ["github", "gitlab"] {
        clis.forge(key).issues(&app, &filter(IssueState::Closed, Some("-x"))).unwrap();
    }

    let calls = clis.calls();
    assert!(calls[0].contains("--state closed") && calls[0].ends_with("--label=-x"), "{calls:?}");
    assert!(calls[1].contains("--closed") && calls[1].ends_with("--label=-x"), "{calls:?}");
}

const GH_ISSUE: &str = r#"{
  "number": 12, "title": "Login fails", "state": "CLOSED", "url": "https://github.com/octo/app/issues/12",
  "labels": [], "assignees": [], "body": "It **fails**.",
  "author": {"login": "mara"}, "createdAt": "2026-01-01T10:00:00Z",
  "comments": [{"author": {"login": "jo"}, "body": "Same here", "createdAt": "2026-01-02T10:00:00Z"}]
}"#;

const GLAB_ISSUE: &str = r#"{
  "iid": 7, "title": "Slow checkout", "state": "opened", "web_url": "https://gitlab.com/acme/tools/api/-/issues/7",
  "labels": [], "assignees": [], "user_notes_count": 2, "description": null,
  "author": {"username": "jonas"}, "created_at": "2026-01-01T10:00:00Z",
  "notes": [
    {"body": "Fixed the pool.", "created_at": "2026-01-03T10:00:00Z", "author": {"username": "mara"}, "system": false},
    {"body": "added ~payments", "created_at": "2026-01-02T12:00:00Z", "author": {"username": "jonas"}, "system": true},
    {"body": "Looking.", "created_at": "2026-01-02T10:00:00Z", "author": {"username": "jonas"}, "system": false}
  ]
}"#;

#[test]
fn a_github_issue_is_read_with_who_opened_it_its_body_and_comments() {
    let clis = Clis::both();
    clis.answer("gh-issue-12.json", GH_ISSUE);

    let (issue, said) = clis.forge("github").issue(&repository("github.com", "octo/app"), 12).unwrap();

    assert_eq!((issue.state, issue.comments), (IssueState::Closed, 1));
    assert_eq!(
        (said.author.as_str(), said.date.as_str(), said.body.as_str()),
        ("mara", "2026-01-01T10:00:00Z", "It **fails**.")
    );
    assert_eq!((said.comments[0].author.as_str(), said.comments[0].body.as_str()), ("jo", "Same here"));
    assert!(clis.calls()[0].starts_with("gh issue view 12 --repo github.com/octo/app --json "), "{:?}", clis.calls());
}

#[test]
fn a_gitlab_issues_comments_are_its_notes_oldest_first_without_gitlabs_own() {
    let clis = Clis::both();
    clis.answer("glab-issue-7.json", GLAB_ISSUE);

    let (_, said) = clis.forge("gitlab").issue(&repository("gitlab.com", "acme/tools/api"), 7).unwrap();

    let bodies: Vec<&str> = said.comments.iter().map(|c| c.body.as_str()).collect();
    assert_eq!((said.author.as_str(), said.body.as_str(), bodies), ("jonas", "", vec!["Looking.", "Fixed the pool."]));
}

#[test]
fn a_cli_that_fails_is_said_with_what_it_said() {
    let clis = Clis::both();

    let read = clis.forge("github").issue(&repository("github.com", "octo/app"), 99);

    assert_eq!(read.unwrap_err().to_string(), "gh failed: no issue 99");
}

#[test]
fn open_in_browser_is_each_clis_own_command() {
    let clis = Clis::both();
    let app = repository("one.dev", "octo/app");

    for key in ["github", "gitlab"] {
        assert!(clis.forge(key).browse(&app, 7).status().unwrap().success());
    }

    assert_eq!(
        clis.calls(),
        ["gh issue view 7 --web --repo one.dev/octo/app", "glab issue view 7 --web --repo https://one.dev/octo/app"]
    );
}

#[test]
fn signing_in_is_each_clis_own_command_for_the_host() {
    let clis = Clis::both();

    let lines = ["github", "gitlab"].map(|key| clis.forge(key).sign_in("git.acme.dev"));

    assert_eq!(lines, ["gh auth login --hostname git.acme.dev", "glab auth login --hostname git.acme.dev"]);
}

#[test]
fn a_host_the_shell_would_read_as_more_than_a_word_is_quoted() {
    let line = Clis::both().forge("github").sign_in("a b;c'd");

    assert_eq!(line, r"gh auth login --hostname 'a b;c'\''d'");
}

#[test]
fn each_package_manager_installs_the_clis_by_the_names_it_packages_them_under() {
    let cases = [
        ("brew", "brew install gh", "brew install glab"),
        ("apt", "sudo apt install gh", "sudo apt install glab"),
        ("dnf", "sudo dnf install gh", "sudo dnf install glab"),
        ("pacman", "sudo pacman -S github-cli", "sudo pacman -S glab"),
    ];
    for (manager, gh, glab) in cases {
        let clis = Clis::managers(&[manager]);

        let installs = ["github", "gitlab"].map(|key| clis.forge(key).install());

        assert_eq!(installs, [Install::Run(gh.to_owned()), Install::Run(glab.to_owned())], "{manager}");
    }
}

#[test]
fn homebrew_comes_first_then_apt_dnf_and_pacman() {
    let order = ["brew", "apt", "dnf", "pacman"];
    let expected = ["brew install gh", "sudo apt install gh", "sudo dnf install gh", "sudo pacman -S github-cli"];

    for (first, line) in expected.iter().enumerate() {
        let install = Clis::managers(&order[first..]).forge("github").install();

        assert_eq!(install, Install::Run((*line).to_owned()));
    }
}

#[test]
fn without_a_package_manager_each_cli_has_its_install_page() {
    let clis = Clis::managers(&[]);

    let installs = ["github", "gitlab"].map(|key| clis.forge(key).install());

    let page = |url: &str| Install::Page(url.to_owned());
    assert_eq!(installs, [page("https://cli.github.com"), page("https://gitlab.com/gitlab-org/cli#installation")]);
}
