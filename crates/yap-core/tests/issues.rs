//! Seam A: the Backend of the issues Plugin (ADR 0022), in-process, on real git repositories, against
//! fake Forges: which one a host is, the states it says, what it sends, and when it asks.

use std::io::{BufReader, PipeWriter, Write};
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use yap_core::{
    Discussion, Ending, Forge, ForgeAccess, ForgeError, ForgeStatus, Install, Issue, IssueComment, IssueFilter,
    IssueState, Reference, Reply, Repository, cli_forges, run_issues_backend,
};

mod common;

use common::Folder;
use common::clis::Clis;

const TIMEOUT: Duration = Duration::from_secs(10);

/// Hosts no adapter of yap's knows, so only what the fakes claim counts.
const ONE: &str = "git@one.test:octo/app.git";
const TWO: &str = "https://two.test/acme/tools/api.git";

/// The Backend's stdout: each line it writes, as the JSON it holds.
struct Lines {
    sink: Sender<Value>,
    pending: Vec<u8>,
}

impl Write for Lines {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.pending.extend_from_slice(bytes);
        while let Some(end) = self.pending.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.pending.drain(..=end).collect();
            // The test may have ended.
            let _ = self.sink.send(serde_json::from_slice(&line).unwrap());
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// What a fake Forge answers, and what it was asked.
struct Script {
    /// The hosts it claims.
    claims: Vec<&'static str>,
    access: ForgeAccess,
    issues: Vec<Issue>,
    /// What `issues` fails with, if it does.
    failure: Option<&'static str>,
    /// What `install` answers.
    install: Install,
    calls: Vec<String>,
}

/// A fake Forge, and the test's hold on it.
#[derive(Clone)]
struct Fake {
    key: &'static str,
    script: Arc<Mutex<Script>>,
}

impl Fake {
    fn new(key: &'static str, claims: &[&'static str]) -> Self {
        let script = Script {
            claims: claims.to_vec(),
            access: ForgeAccess::SignedIn,
            issues: Vec::new(),
            failure: None,
            install: Install::Run(format!("get {key}")),
            calls: Vec::new(),
        };
        Self { key, script: Arc::new(Mutex::new(script)) }
    }

    fn set(&self, change: impl FnOnce(&mut Script)) {
        change(&mut self.script.lock().unwrap());
    }

    /// What it was asked, one line each.
    fn calls(&self) -> Vec<String> {
        self.script.lock().unwrap().calls.clone()
    }

    fn asked(&self, call: String) {
        self.script.lock().unwrap().calls.push(call);
    }
}

impl Forge for Fake {
    fn key(&self) -> &'static str {
        self.key
    }

    fn name(&self) -> &'static str {
        match self.key {
            "github" => "GitHub",
            _ => "GitLab",
        }
    }

    fn status(&self, host: &str) -> Result<ForgeStatus, ForgeError> {
        self.asked(format!("status {host}"));
        let script = self.script.lock().unwrap();
        let claims = script.claims.contains(&host);
        Ok(ForgeStatus { claims, access: script.access.clone(), cli: format!("{}-cli", self.key) })
    }

    fn sign_in(&self, host: &str) -> String {
        format!("{} login {host}", self.key)
    }

    fn install(&self) -> Install {
        self.script.lock().unwrap().install.clone()
    }

    fn issues(&self, repository: &Repository, filter: &IssueFilter) -> Result<Vec<Issue>, ForgeError> {
        let (host, slug, label) = (&repository.host, &repository.slug, filter.label.as_deref().unwrap_or("-"));
        self.asked(format!("issues {host}/{slug} {} {label}", filter.state.name()));
        let script = self.script.lock().unwrap();
        match script.failure {
            Some(said) => Err(ForgeError::Failed { cli: "fake".to_owned(), said: said.to_owned() }),
            None => Ok(script.issues.clone()),
        }
    }

    fn issue(&self, _: &Repository, number: u64) -> Result<(Issue, Discussion), ForgeError> {
        self.asked(format!("issue {number}"));
        let comment = |author: &str, body: &str| IssueComment {
            author: author.to_owned(),
            date: "2026-01-03T12:00:00Z".to_owned(),
            body: body.to_owned(),
        };
        let discussion = Discussion {
            author: "mara".to_owned(),
            date: "2026-01-02T12:00:00Z".to_owned(),
            body: "It **fails**.".to_owned(),
            comments: vec![comment("jo", "Same here"), comment("mara", "Fixed")],
        };
        Ok((issue(number), discussion))
    }

    fn browse(&self, repository: &Repository, number: u64) -> Command {
        self.asked(format!("browse {}/{} {number}", repository.host, repository.slug));
        Command::new("true")
    }
}

fn issue(number: u64) -> Issue {
    Issue {
        number,
        title: "Login fails".to_owned(),
        state: IssueState::Open,
        labels: vec!["bug".to_owned()],
        assignees: vec!["jo".to_owned(), "mara".to_owned()],
        comments: 2,
        url: format!("https://one.test/octo/app/issues/{number}"),
    }
}

/// The two fake Forges, `github` claiming `one.test` and `gitlab` claiming `two.test`.
fn fakes() -> (Fake, Fake) {
    (Fake::new("github", &["one.test"]), Fake::new("gitlab", &["two.test"]))
}

/// A repository whose `origin` is `remote`.
fn repo(remote: &str) -> Folder {
    let folder = Folder::repo(&[("a.txt", "a")]);
    folder.git(&["remote", "add", "origin", remote]);
    folder
}

/// A Place as the `workspace` line names it.
fn place(folder: &Folder, name: &str, worktree: bool) -> Value {
    json!({ "root": folder.path(), "name": name, "badges": [], "git": true, "worktree": worktree })
}

/// The `workspace` line's message for `places`, the first its root.
fn workspace(places: &[Value]) -> Value {
    let root = places.first().map_or_else(|| json!("/nowhere"), |p| p["root"].clone());
    json!({ "root": root, "places": places })
}

/// A running Backend, and what it writes.
struct Backend {
    input: PipeWriter,
    lines: Receiver<Value>,
}

impl Backend {
    /// Starts it as yap does for a Card a command opened with `input` and waits on: the input, that
    /// it waits, the Workspace of `places`, and the setting `issues.forges`.
    fn start(forges: &(Fake, Fake), input: Value, places: &[Value], set: Value) -> Self {
        Self::start_in(forges, input, workspace(places), set)
    }

    /// The same, in `workspace`, the `workspace` line's message.
    fn start_in(forges: &(Fake, Fake), input: Value, workspace: Value, set: Value) -> Self {
        let forges = forges.clone();
        Self::run(move || vec![Box::new(forges.0), Box::new(forges.1)], input, workspace, set)
    }

    /// The same, reaching Issues through what `forges` makes.
    fn run(
        forges: impl FnOnce() -> Vec<Box<dyn Forge>> + Send + 'static,
        input: Value,
        workspace: Value,
        set: Value,
    ) -> Self {
        let mut backend = Self::spawn(forges);
        backend.write("input", input);
        backend.write("waiting", json!(true));
        backend.write("workspace", workspace);
        backend.write("settings", json!({ "forges": set }));
        backend
    }

    /// Starts it with nothing written to it yet, reaching Issues through what `forges` makes.
    fn spawn(forges: impl FnOnce() -> Vec<Box<dyn Forge>> + Send + 'static) -> Self {
        let (read, write) = std::io::pipe().unwrap();
        let (sink, lines) = mpsc::channel();
        std::thread::spawn(move || {
            let forges = forges();
            run_issues_backend(BufReader::new(read), Lines { sink, pending: Vec::new() }, forges).unwrap();
        });
        Self { input: write, lines }
    }

    fn open(forges: &(Fake, Fake), places: &[Value]) -> Self {
        Self::start(forges, Value::Null, places, json!({}))
    }

    fn write(&mut self, from: &str, message: Value) {
        writeln!(self.input, "{}", json!({ "from": from, "message": message })).unwrap();
    }

    /// Sends the Card's `message` to it.
    fn ask(&mut self, message: Value) {
        self.write("card", message);
    }

    /// The next message to the Card under `key`, skipping the rest.
    fn next(&self, key: &str) -> Value {
        loop {
            let line = self.lines.recv_timeout(TIMEOUT).expect("the Backend sent the Card nothing");
            assert_eq!(line["to"], "card", "{line}");
            if let Some(value) = line["message"].get(key) {
                return value.clone();
            }
        }
    }

    /// The next view of a repository that isn't still being asked about.
    fn view(&self) -> Value {
        loop {
            let view = self.next("view");
            if view["status"] != "loading" {
                return view;
            }
        }
    }

    /// The next response it gives the waiting command, skipping what the Card hears.
    fn response(&self) -> Value {
        loop {
            let mut line = self.lines.recv_timeout(TIMEOUT).expect("the Backend didn't respond");
            if line["to"] == "respond" {
                return line["message"].take();
            }
        }
    }

    /// The next Terminal it asks yap for, skipping what the Card hears.
    fn terminal(&self) -> Value {
        loop {
            let mut line = self.lines.recv_timeout(TIMEOUT).expect("the Backend asked for no Terminal");
            if line["to"] == "terminal" {
                return line["message"].take();
            }
        }
    }

    /// Waits until it has read everything written before: it answers in order, and this asks for
    /// something it answers without a Forge's Issues.
    fn settle(&mut self) {
        self.ask(json!({ "open": 1 }));
        self.next("issue");
    }
}

/// The view of a repository on `remote`, with the fakes and setting as given.
fn view_of(forges: &(Fake, Fake), remote: &str, set: Value) -> Value {
    let folder = repo(remote);
    Backend::start(forges, Value::Null, &[place(&folder, "app", false)], set).view()
}

#[test]
fn the_open_issues_are_sent_ready_to_draw() {
    let forges = fakes();
    forges.0.set(|s| s.issues = vec![issue(12)]);
    let app = repo(ONE);

    let view = Backend::open(&forges, &[place(&app, "app", false)]).view();

    assert_eq!(
        view,
        json!({
            "repo": "one.test/octo/app", "title": "Issues · app", "state": "open", "label": null,
            "labelTitle": null, "status": "ready", "message": null, "count": "1 open",
            "issues": [{
                "number": 12, "numberText": "#12", "title": "Login fails", "state": "open",
                "labels": [{ "name": "bug", "title": "Only Issues labelled bug" }], "assignee": "jo, mara",
                "comments": 2, "commentsText": "2 comments", "url": "https://one.test/octo/app/issues/12",
                "reference": {
                    "chip": "#12 Login fails",
                    "say": "GitHub issue #12 in octo/app: \"Login fails\", https://one.test/octo/app/issues/12",
                    "reply": { "data": {
                        "forge": "github", "host": "one.test", "repo": "octo/app", "number": 12,
                        "url": "https://one.test/octo/app/issues/12"
                    } }
                }
            }]
        })
    );
}

#[test]
fn it_says_it_is_loading_while_it_asks() {
    let forges = fakes();
    let app = repo(ONE);

    let backend = Backend::open(&forges, &[place(&app, "app", false)]);

    let view = backend.next("view");
    assert_eq!((&view["status"], &view["message"]), (&json!("loading"), &json!("Asking one.test…")), "{view}");
}

#[test]
fn a_hosts_forge_is_the_one_whose_status_claims_it() {
    let forges = fakes();

    let view = view_of(&forges, TWO, json!({}));

    assert_eq!(view["status"], "ready", "{view}");
    assert_eq!(forges.1.calls(), ["status two.test", "issues two.test/acme/tools/api open -"]);
}

#[test]
fn a_host_the_setting_names_is_that_forges_whatever_the_others_claim() {
    let forges = fakes();

    let view = view_of(&forges, ONE, json!({ "ONE.test": "gitlab" }));

    assert_eq!(view["status"], "ready", "{view}");
    assert!(forges.0.calls().is_empty(), "{:?}", forges.0.calls());
}

#[test]
fn a_host_no_forge_claims_is_unknown() {
    let view = view_of(&fakes(), "git@git.acme.test:tools/shop.git", json!({}));

    assert_eq!(
        (&view["status"], &view["message"]),
        (&json!("unknown host"), &json!("git.acme.test isn't a host yap knows"))
    );
    assert!(view["detail"].as_str().unwrap().starts_with("neither github-cli nor gitlab-cli has"), "{view}");
}

#[test]
fn a_forge_whose_cli_isnt_installed_is_said_to_be_missing() {
    let forges = fakes();
    forges.0.set(|s| s.access = ForgeAccess::Missing("Install it.".to_owned()));

    let view = view_of(&forges, ONE, json!({}));

    assert_eq!(
        (&view["status"], &view["message"], &view["detail"]),
        (&json!("missing"), &json!("github-cli isn't installed"), &json!("Install it."))
    );
}

#[test]
fn a_host_the_cli_has_no_account_for_is_signed_out() {
    let forges = fakes();
    forges.0.set(|s| s.access = ForgeAccess::SignedOut("not logged in".to_owned()));

    let view = view_of(&forges, ONE, json!({}));

    assert_eq!(
        (&view["status"], &view["message"], &view["detail"]),
        (&json!("signed out"), &json!("not signed in to one.test"), &json!("not logged in"))
    );
}

#[test]
fn a_forge_that_fails_is_said_with_what_it_said() {
    let forges = fakes();
    forges.0.set(|s| s.failure = Some("rate limited"));

    let view = view_of(&forges, ONE, json!({}));

    assert_eq!((&view["status"], &view["message"]), (&json!("failed"), &json!("fake failed: rate limited")));
}

#[test]
fn without_a_repository_on_a_server_it_says_so() {
    let local = Folder::repo(&[("a.txt", "a")]);

    let view = Backend::open(&fakes(), &[place(&local, "local", false)]).view();

    assert_eq!(view["status"], "none", "{view}");
}

#[test]
fn a_remote_other_than_origin_names_the_repository_when_there_is_no_origin() {
    let forges = fakes();
    let folder = Folder::repo(&[("a.txt", "a")]);
    folder.git(&["remote", "add", "upstream", ONE]);

    let view = Backend::open(&forges, &[place(&folder, "app", false)]).view();

    assert_eq!(view["repo"], "one.test/octo/app", "{view}");
}

#[test]
fn a_worktree_and_its_main_checkout_are_one_repository() {
    let (app, api) = (repo(ONE), repo(TWO));
    let elsewhere = Folder::new();
    let tree = elsewhere.path().join("fix");
    app.git(&["worktree", "add", "-q", tree.to_str().unwrap()]);
    let tree = json!({ "root": tree, "name": "fix", "badges": ["fix"], "git": true, "worktree": true });
    let plain = Folder::new();
    let plain = json!({ "root": plain.path(), "name": "notes", "badges": [], "git": false, "worktree": false });

    let backend = Backend::open(&fakes(), &[tree, place(&app, "app", false), place(&api, "api", false), plain]);

    assert_eq!(
        backend.next("repositories"),
        json!([{ "id": "one.test/octo/app", "name": "app" }, { "id": "two.test/acme/tools/api", "name": "api" }])
    );
}

#[test]
fn the_workspace_roots_repository_is_shown_first_and_another_when_picked() {
    let (app, api) = (repo(ONE), repo(TWO));
    let mut backend = Backend::open(&fakes(), &[place(&api, "api", false), place(&app, "app", false)]);
    let first = backend.view();

    backend.ask(json!({ "repo": "one.test/octo/app" }));
    let second = backend.view();

    assert_eq!((&first["title"], &second["title"]), (&json!("Issues · api"), &json!("Issues · app")));
}

#[test]
fn the_input_says_which_repository_state_and_label_to_show() {
    let forges = fakes();
    let (app, api) = (repo(ONE), repo(TWO));
    let places = [place(&app, "app", false), place(&api, "api", false)];
    let input = json!({ "repo": "acme/tools/api", "state": "closed", "label": "bug" });

    let view = Backend::start(&forges, input, &places, json!({})).view();

    assert_eq!(
        (&view["repo"], &view["labelTitle"]),
        (&json!("two.test/acme/tools/api"), &json!("Only Issues labelled bug"))
    );
    assert_eq!(forges.1.calls()[1], "issues two.test/acme/tools/api closed bug");
}

#[test]
fn a_repo_input_that_isnt_the_workspaces_is_said_and_the_workspace_roots_repository_is_shown() {
    let (app, api) = (repo(ONE), repo(TWO));
    let places = [place(&app, "app", false), place(&api, "api", false)];
    // The root isn't the first Place, so its repository isn't just the first one found.
    let rooted = json!({ "root": api.path(), "places": places });

    let backend = Backend::start_in(&fakes(), json!({ "repo": "no/such" }), rooted, json!({}));

    assert_eq!(backend.next("error"), "no/such isn't a repository of the Workspace");
    assert_eq!(backend.view()["repo"], "two.test/acme/tools/api");
}

#[test]
fn an_opened_issue_comes_with_who_opened_it_its_body_and_its_comments() {
    let app = repo(ONE);
    let mut backend = Backend::open(&fakes(), &[place(&app, "app", false)]);
    backend.view();

    backend.ask(json!({ "open": 12 }));
    let issue = backend.next("issue");

    // Noon UTC is the same day in nearly every time zone, which the date is written in.
    let said = |value: &Value, start: &str| assert!(value.as_str().unwrap().starts_with(start), "{value}");
    said(&issue["openedBy"], "opened by mara · 2 Jan 2026, ");
    said(&issue["thread"][0]["header"], "jo · 3 Jan 2026, ");
    assert_eq!((&issue["body"], &issue["thread"][1]["body"]), (&json!("It **fails**."), &json!("Fixed")));
    assert_eq!((&issue["comments"], &issue["commentsText"]), (&json!(2), &json!("2 comments")));
    assert_eq!(issue["repo"], "one.test/octo/app");
}

#[test]
fn the_inputs_number_opens_that_issue() {
    let app = repo(ONE);

    let backend = Backend::start(&fakes(), json!({ "number": 12 }), &[place(&app, "app", false)], json!({}));

    assert_eq!(backend.next("show"), 12);
    assert_eq!(backend.next("issue")["number"], 12);
}

#[test]
fn the_inputs_number_waits_until_the_forge_is_ready() {
    let forges = fakes();
    forges.0.set(|s| s.access = ForgeAccess::SignedOut(String::new()));
    let app = repo(ONE);
    let mut backend = Backend::start(&forges, json!({ "number": 12 }), &[place(&app, "app", false)], json!({}));
    backend.view();
    forges.0.set(|s| s.access = ForgeAccess::SignedIn);

    backend.ask(json!({ "refresh": {} }));

    assert_eq!(backend.next("show"), 12);
    assert_eq!(backend.next("issue")["number"], 12);
}

#[test]
fn open_or_closed_and_a_label_ask_the_forge_again() {
    let forges = fakes();
    let app = repo(ONE);
    let mut backend = Backend::open(&forges, &[place(&app, "app", false)]);
    backend.view();

    backend.ask(json!({ "state": "closed" }));
    let closed = backend.view();
    backend.ask(json!({ "label": "-x" }));
    backend.view();

    assert_eq!(closed["count"], "0 closed");
    assert_eq!(forges.0.calls()[2..], ["issues one.test/octo/app closed -", "issues one.test/octo/app closed -x"]);
}

#[test]
fn refresh_asks_the_forge_again_for_the_list_and_the_open_issue() {
    let forges = fakes();
    let app = repo(ONE);
    let mut backend = Backend::open(&forges, &[place(&app, "app", false)]);
    backend.view();

    backend.ask(json!({ "refresh": { "open": 12 } }));
    backend.next("issue");

    assert_eq!(forges.0.calls()[2..], ["status one.test", "issues one.test/octo/app open -", "issue 12"]);
}

#[test]
fn the_forge_is_not_asked_again_unless_you_ask() {
    let forges = fakes();
    let app = repo(ONE);
    let mut backend = Backend::open(&forges, &[place(&app, "app", false)]);
    backend.view();
    let asked = forges.0.calls().len();

    backend.ask(json!({ "open": 1 }));

    // What it writes next answers the question: nothing came by itself in between.
    let line = backend.lines.recv_timeout(TIMEOUT).expect("the Backend didn't answer");
    assert!(line["message"]["issue"].is_object(), "{line}");
    assert_eq!(forges.0.calls()[asked..], ["issue 1"]);
}

#[test]
fn a_workspace_that_keeps_the_repository_shown_asks_nothing() {
    let forges = fakes();
    let (app, api) = (repo(ONE), repo(TWO));
    let mut backend = Backend::open(&forges, &[place(&app, "app", false)]);
    backend.view();
    let asked = forges.0.calls().len();

    backend.write("workspace", workspace(&[place(&app, "app", false), place(&api, "api", false)]));
    backend.settle();

    assert_eq!(forges.0.calls()[asked..], ["issue 1"]);
}

#[test]
fn a_workspace_that_loses_the_repository_shown_asks_for_another() {
    let forges = fakes();
    let (app, api) = (repo(ONE), repo(TWO));
    let mut backend = Backend::open(&forges, &[place(&app, "app", false)]);
    backend.view();

    backend.write("workspace", workspace(&[place(&api, "api", false)]));

    assert_eq!(backend.view()["repo"], "two.test/acme/tools/api");
}

#[test]
fn a_setting_that_makes_the_shown_host_another_forges_asks_that_one() {
    let forges = fakes();
    let app = repo(ONE);
    let mut backend = Backend::open(&forges, &[place(&app, "app", false)]);
    backend.view();

    backend.write("settings", json!({ "forges": { "one.test": "gitlab" } }));
    backend.view();

    assert_eq!(forges.1.calls(), ["status one.test", "issues one.test/octo/app open -"]);
}

#[test]
fn a_setting_that_leaves_the_shown_hosts_forge_as_it_was_asks_nothing() {
    for set in [json!({ "one.test": "github" }), json!({ "elsewhere.test": "gitlab" })] {
        let forges = fakes();
        let app = repo(ONE);
        let mut backend = Backend::open(&forges, &[place(&app, "app", false)]);
        backend.view();
        let asked = forges.0.calls().len();

        backend.write("settings", json!({ "forges": set }));
        backend.settle();

        assert_eq!(forges.0.calls()[asked..], ["issue 1"], "{set}");
        assert!(forges.1.calls().is_empty(), "{set}");
    }
}

#[test]
fn open_in_browser_runs_the_forges_command_for_the_repository_shown() {
    let forges = fakes();
    let app = repo(ONE);
    let mut backend = Backend::open(&forges, &[place(&app, "app", false)]);
    backend.view();

    backend.ask(json!({ "browse": 7 }));
    backend.settle();

    assert!(forges.0.calls().contains(&"browse one.test/octo/app 7".to_owned()), "{:?}", forges.0.calls());
}

#[test]
fn an_opened_issues_reference_names_it_without_its_body_or_comments() {
    let app = repo(TWO);
    let mut backend = Backend::open(&fakes(), &[place(&app, "app", false)]);
    backend.view();

    backend.ask(json!({ "open": 7 }));
    let reference = backend.next("issue")["reference"].take();

    let url = "https://one.test/octo/app/issues/7";
    assert_eq!(
        reference,
        json!({
            "chip": "#7 Login fails",
            "say": format!("GitLab issue #7 in acme/tools/api: \"Login fails\", {url}"),
            "reply": { "data": {
                "forge": "gitlab", "host": "two.test", "repo": "acme/tools/api", "number": 7, "url": url
            } }
        })
    );
}

#[test]
fn a_reply_with_an_issues_reference_carries_its_data() {
    let forges = fakes();
    forges.0.set(|s| s.issues = vec![issue(12)]);
    let app = repo(ONE);
    let mut view = Backend::open(&forges, &[place(&app, "app", false)]).view();
    // As yap's page does: the Reply's part of the Reference, with the Plugin's name.
    let mut added = view["issues"][0]["reference"]["reply"].take();
    added["plugin"] = "issues".into();
    let added: Reference = serde_json::from_value(added).unwrap();

    let output = Ending::Replied(Reply::new(None, vec![added])).output();

    let output: Value = serde_json::from_str(&output).unwrap();
    assert_eq!(output["references"][0]["data"]["number"], 12, "{output}");
    assert_eq!(output["references"][0]["data"]["repo"], "octo/app", "{output}");
}

#[test]
fn with_pick_the_card_is_told_an_agent_waits() {
    let app = repo(ONE);

    let backend = Backend::start(&fakes(), json!({ "pick": true }), &[place(&app, "app", false)], json!({}));

    assert_eq!(backend.next("pick"), true);
}

#[test]
fn a_picked_issue_answers_the_waiting_command() {
    let forges = fakes();
    forges.0.set(|s| s.issues = vec![issue(12)]);
    let app = repo(ONE);
    let input = json!({ "pick": true, "label": "ready-for-agent" });
    let mut backend = Backend::start(&forges, input, &[place(&app, "app", false)], json!({}));
    backend.view();

    backend.ask(json!({ "pick": 12 }));

    assert_eq!(
        backend.response(),
        json!({
            "forge": "github", "host": "one.test", "repo": "octo/app", "number": 12, "title": "Login fails",
            "url": "https://one.test/octo/app/issues/12"
        })
    );
    assert_eq!(forges.0.calls()[1], "issues one.test/octo/app open ready-for-agent");
}

#[test]
fn a_card_no_command_waits_on_offers_no_pick_whatever_its_input_says() {
    let forges = fakes();
    forges.0.set(|s| s.issues = vec![issue(12)]);
    let app = repo(ONE);
    let claimed = forges.clone();
    let mut backend = Backend::spawn(move || vec![Box::new(claimed.0), Box::new(claimed.1)]);

    // As yap starts it for a Card restored with the Layout.
    backend.write("input", json!({ "pick": true }));
    backend.write("waiting", json!(false));
    backend.write("workspace", workspace(&[place(&app, "app", false)]));
    backend.write("settings", json!({ "forges": {} }));
    let mut told = Vec::new();
    while !told.last().is_some_and(|m: &Value| m["view"]["status"] == "ready") {
        told.push(backend.lines.recv_timeout(TIMEOUT).expect("no view")["message"].take());
    }
    backend.ask(json!({ "pick": 12 }));

    assert!(told.iter().all(|m| m.get("pick").is_none()), "{told:?}");
    // `next` fails on a line that isn't for the Card, as an answer to the command would be.
    backend.settle();
}

#[test]
fn once_the_command_stops_waiting_the_card_is_told_and_pick_answers_nothing() {
    let forges = fakes();
    forges.0.set(|s| s.issues = vec![issue(12)]);
    let app = repo(ONE);
    let mut backend = Backend::start(&forges, json!({ "pick": true }), &[place(&app, "app", false)], json!({}));
    backend.view();

    backend.write("waiting", json!(false));
    backend.ask(json!({ "pick": 12 }));

    assert_eq!(backend.next("pick"), false);
    backend.settle();
}

#[test]
fn an_opened_issue_can_be_picked_when_the_list_doesnt_have_it() {
    let app = repo(ONE);
    let input = json!({ "pick": true, "number": 40 });
    let mut backend = Backend::start(&fakes(), input, &[place(&app, "app", false)], json!({}));
    backend.next("issue");

    backend.ask(json!({ "pick": 40 }));

    assert_eq!(backend.response()["number"], 40);
}

#[test]
fn without_pick_nothing_answers_the_command() {
    let forges = fakes();
    forges.0.set(|s| s.issues = vec![issue(12)]);
    let app = repo(ONE);
    let mut backend = Backend::open(&forges, &[place(&app, "app", false)]);
    backend.view();

    backend.ask(json!({ "pick": 12 }));
    backend.ask(json!({ "open": 1 }));

    // `next` fails on a line that isn't for the Card.
    backend.next("issue");
}

/// A Backend showing `ONE`'s repository while its CLI's access is `access`, and its view.
fn with_access(forges: &(Fake, Fake), access: ForgeAccess) -> (Backend, Value, Folder) {
    forges.0.set(|s| s.access = access);
    let app = repo(ONE);
    let backend = Backend::open(forges, &[place(&app, "app", false)]);
    let view = backend.view();
    (backend, view, app)
}

#[test]
fn a_missing_cli_is_installed_in_a_terminal_it_hears_of() {
    let forges = fakes();
    let (mut backend, view, _app) = with_access(&forges, ForgeAccess::Missing(String::new()));

    backend.ask(json!({ "install": "github" }));

    assert_eq!(view["install"], json!([{ "forge": "github", "label": "Install" }]), "{view}");
    assert_eq!(backend.terminal(), json!({ "run": "get github", "id": "install" }));
}

#[test]
fn without_a_package_manager_a_missing_cli_comes_with_its_install_page() {
    let forges = fakes();
    forges.0.set(|s| s.install = Install::Page("https://cli.test".to_owned()));

    let (_backend, view, _app) = with_access(&forges, ForgeAccess::Missing(String::new()));

    assert_eq!((&view["pages"], &view["install"]), (&json!(["https://cli.test"]), &Value::Null), "{view}");
}

#[test]
fn signed_out_signs_in_to_the_host_in_a_terminal_it_hears_of() {
    let forges = fakes();
    let (mut backend, view, _app) = with_access(&forges, ForgeAccess::SignedOut(String::new()));

    backend.ask(json!({ "signIn": "github" }));

    assert_eq!(view["signIn"], json!([{ "forge": "github", "label": "Sign in" }]));
    assert_eq!(backend.terminal(), json!({ "run": "github login one.test", "id": "sign in" }));
}

#[test]
fn an_unknown_host_offers_to_sign_in_with_either_cli() {
    let forges = fakes();
    let app = repo("git@git.acme.test:tools/shop.git");
    let mut backend = Backend::open(&forges, &[place(&app, "app", false)]);
    let view = backend.view();

    backend.ask(json!({ "signIn": "gitlab" }));

    assert_eq!(
        view["signIn"],
        json!([
            { "forge": "github", "label": "Sign in with github-cli" },
            { "forge": "gitlab", "label": "Sign in with gitlab-cli" }
        ])
    );
    assert_eq!(backend.terminal()["run"], "gitlab login git.acme.test");
}

/// A Backend on a host neither CLI knows, with the real adapters on the fake CLIs in `clis`, and its
/// view. The CLIs and the repository last as long as what's returned.
fn on_an_unknown_host(clis: Clis) -> (Backend, Value, (Clis, Folder)) {
    let app = repo("git@git.acme.test:tools/shop.git");
    let shown = workspace(&[place(&app, "app", false)]);
    let path = clis.path().as_os_str().to_owned();
    let backend = Backend::run(move || cli_forges(Some(&path)), Value::Null, shown, json!({}));
    let view = backend.view();
    (backend, view, (clis, app))
}

#[test]
fn an_unknown_host_offers_to_sign_in_with_the_installed_cli_and_to_install_the_other() {
    let clis = Clis::with(&["gh"]);
    clis.program("brew");

    let (mut backend, view, _kept) = on_an_unknown_host(clis);
    backend.ask(json!({ "install": "gitlab" }));

    assert_eq!(view["status"], "unknown host", "{view}");
    assert_eq!(view["signIn"], json!([{ "forge": "github", "label": "Sign in with gh" }]));
    assert_eq!(view["install"], json!([{ "forge": "gitlab", "label": "Install glab" }]));
    assert_eq!(backend.terminal(), json!({ "run": "brew install glab", "id": "install" }));
}

#[test]
fn an_unknown_host_offers_to_install_both_clis_when_neither_is() {
    let clis = Clis::managers(&["brew"]);

    let (_backend, view, _kept) = on_an_unknown_host(clis);

    assert_eq!(view["signIn"], Value::Null, "{view}");
    assert_eq!(
        view["install"],
        json!([{ "forge": "github", "label": "Install gh" }, { "forge": "gitlab", "label": "Install glab" }])
    );
}

#[test]
fn an_unknown_host_comes_with_the_install_page_of_a_missing_cli_without_a_package_manager() {
    let (_backend, view, _kept) = on_an_unknown_host(Clis::with(&["gh"]));

    assert_eq!(view["pages"], json!(["https://gitlab.com/gitlab-org/cli#installation"]), "{view}");
    assert_eq!(view["install"], Value::Null, "{view}");
}

#[test]
fn a_terminal_that_ends_asks_the_forges_status_again() {
    let forges = fakes();
    let (mut backend, _, _app) = with_access(&forges, ForgeAccess::SignedOut(String::new()));
    forges.0.set(|s| s.access = ForgeAccess::SignedIn);

    backend.write("terminal", json!({ "id": "sign in", "ended": true }));

    assert_eq!(backend.view()["status"], "ready");
    assert_eq!(forges.0.calls(), ["status one.test", "status one.test", "issues one.test/octo/app open -"]);
}

#[test]
fn a_terminal_closed_before_its_command_ended_asks_nothing() {
    let forges = fakes();
    let (mut backend, _, _app) = with_access(&forges, ForgeAccess::SignedOut(String::new()));

    backend.write("terminal", json!({ "id": "sign in", "closed": true }));
    backend.ask(json!({ "refresh": {} }));
    backend.view();

    assert_eq!(forges.0.calls(), ["status one.test", "status one.test"]);
}

#[test]
fn nothing_is_installed_or_signed_in_to_when_the_card_doesnt_offer_it() {
    let forges = fakes();
    let app = repo(ONE);
    let mut backend = Backend::open(&forges, &[place(&app, "app", false)]);
    backend.view();

    backend.ask(json!({ "install": "github" }));
    backend.ask(json!({ "signIn": "github" }));
    backend.ask(json!({ "open": 1 }));

    // `next` fails on a line that isn't for the Card.
    backend.next("issue");
}
