//! The Backend of the issues Plugin, a Built-in Plugin (ADR 0022): `yap backend issues`. It owns the
//! Issues: it reads the Places of its window's Workspace, asks git which repository each belongs to,
//! and asks the Forge of the one shown for its Issues. Its input, `{repo, state, label, number,
//! pick}`, all optional, says which repository (`owner/repo`, or a Place's root), Open or Closed,
//! which label, an Issue to open, and whether an Agent asks you to pick one, which the Card offers only
//! while a command waits on it (`{"from":"waiting"}`). The Card asks
//! `{"pick": number}`, `{"repo": id}`, `{"state": "open"|"closed"}`,
//! `{"label": name|null}`, `{"open": number}`, `{"browse": number}` and `{"refresh": {"open":
//! number|null}}`, and hears what `card` says. For `{"signIn": key}` and `{"install": key}` it
//! opens a Terminal (ADR 0015), and asks the Forge's status again once that Terminal's command ends
//! (ADR 0021). It asks the Forge only when one of these, the Workspace or `issues.forges` asks for
//! it: never on a timer.

mod card;
mod forge;
mod repository;

pub use forge::{
    Discussion, Forge, ForgeAccess, ForgeError, ForgeStatus, Install, Issue, IssueComment, IssueFilter, IssueState,
    Repository, cli_forges,
};

use std::io::{BufRead, Write};
use std::rc::Rc;
use std::sync::mpsc::{self, Sender};

use serde_json::{Map, Value, json};

use card::{At, Status};
use repository::Local;

/// What the loop hears.
enum Event {
    /// The input the Card was opened with.
    Input(Value),
    /// The Workspace of the Card's window, now.
    Workspace(Value),
    /// The Plugin's settings, as they apply now.
    Settings(Value),
    /// Whether a command waits on the Card, now.
    Waiting(bool),
    /// The Card asked for something.
    Card(Value),
    /// The command of a Terminal it opened ended.
    Ended,
    /// The Card is closing.
    Closed,
}

/// Why the repository shown has no Issues to list: the status the Card draws, and what it says.
struct Problem {
    status: Status,
    message: String,
    detail: String,
    /// The Forges to offer signing in with, and those to offer installing the CLI of.
    sign_in: Vec<Offer>,
    install: Vec<Offer>,
}

/// Something the Card offers to do with a Forge: which one, and what its button says.
type Offer = (Rc<dyn Forge>, String);

impl From<ForgeError> for Problem {
    fn from(error: ForgeError) -> Self {
        let status = if matches!(error, ForgeError::Missing(_)) { Status::Missing } else { Status::Failed };
        Self { status, message: error.to_string(), detail: String::new(), sign_in: Vec::new(), install: Vec::new() }
    }
}

/// The Forge of a host, and whether it can be asked about it.
struct Chosen {
    forge: Rc<dyn Forge>,
    status: ForgeStatus,
}

/// The Forge of the repository shown, ready to be asked: which one, and the repository on it.
struct Connection {
    forge: Rc<dyn Forge>,
    repository: Repository,
}

/// The Issues of the Workspace's repositories, and the one the Card shows.
struct Issues<W> {
    output: W,
    forges: Vec<Rc<dyn Forge>>,
    /// The setting `issues.forges`: a Forge's key by host.
    settings: Map<String, Value>,
    repositories: Vec<Local>,
    /// The repository shown.
    shown: Option<Local>,
    /// Which of `forges` the shown host is, once asked and found.
    forge: Option<Rc<dyn Forge>>,
    connection: Option<Connection>,
    filter: IssueFilter,
    /// The view last sent whole.
    view: Value,
    /// Whether the input asks for you to pick an Issue.
    asks_pick: bool,
    /// Whether a command waits on the Card for its answer.
    waited: bool,
    /// The Issues listed, and the one opened last, of the repository shown: what you can pick.
    listed: Vec<forge::Issue>,
    opened: Option<forge::Issue>,
    /// The Issue the input names, until the Forge is ready to be asked for it.
    pending: Option<u64>,
}

impl<W: Write> Issues<W> {
    fn write(&mut self, to: &str, message: Value) -> std::io::Result<()> {
        writeln!(self.output, "{}", json!({ "to": to, "message": message }))?;
        self.output.flush()
    }

    fn send(&mut self, message: Value) -> std::io::Result<()> {
        self.write("card", message)
    }

    /// The key `issues.forges` gives `host`.
    fn set_for(&self, host: &str) -> Option<&str> {
        self.settings.iter().find(|(h, _)| h.eq_ignore_ascii_case(host)).and_then(|(_, key)| key.as_str())
    }

    /// The adapter known by `key`.
    fn keyed(&self, key: &str) -> Option<Rc<dyn Forge>> {
        self.forges.iter().find(|f| f.key() == key).map(Rc::clone)
    }

    /// The Forge of `host`: the one `issues.forges` names, else the first whose `status` claims it.
    fn choose(&self, host: &str) -> Result<Chosen, Problem> {
        // Each Forge that answered, and its CLI as it was found.
        let mut clis = Vec::new();
        if let Some(key) = self.set_for(host) {
            if let Some(forge) = self.keyed(key) {
                let status = forge.status(host)?;
                return Ok(Chosen { forge, status });
            }
        } else {
            // One Forge that can't tell doesn't keep the next from claiming the host.
            let mut failed = None;
            for forge in &self.forges {
                match forge.status(host) {
                    Ok(status) if status.claims => return Ok(Chosen { forge: Rc::clone(forge), status }),
                    Ok(status) => clis.push((Rc::clone(forge), status)),
                    Err(e) => failed = Some(e),
                }
            }
            if let Some(e) = failed {
                return Err(e.into());
            }
        }
        let (mut sign_in, mut install) = (Vec::new(), Vec::new());
        for (forge, status) in &clis {
            match status.access {
                ForgeAccess::Missing(_) => install.push((Rc::clone(forge), format!("Install {}", status.cli))),
                _ => sign_in.push((Rc::clone(forge), format!("Sign in with {}", status.cli))),
            }
        }
        let names: Vec<&str> = clis.iter().map(|(_, status)| status.cli.as_str()).collect();
        Err(Problem {
            sign_in,
            install,
            status: Status::UnknownHost,
            message: format!("{host} isn't a host yap knows"),
            detail: format!(
                "neither {} has an account there: sign in with the one that fits, or name its Forge in the setting \
                 issues.forges",
                names.join(" nor ")
            ),
        })
    }

    /// Readies the Forge of `local`, or says why it can't be asked.
    fn connect(&mut self, local: &Local) -> Result<Connection, Problem> {
        let host = &local.host;
        let Chosen { forge, status } = self.choose(host)?;
        self.forge = Some(Rc::clone(&forge));
        match status.access {
            ForgeAccess::Missing(detail) => Err(Problem {
                status: Status::Missing,
                message: format!("{} isn't installed", status.cli),
                detail,
                sign_in: Vec::new(),
                install: vec![(forge, "Install".to_owned())],
            }),
            ForgeAccess::SignedOut(said) => Err(Problem {
                status: Status::SignedOut,
                message: format!("not signed in to {host}"),
                detail: said,
                sign_in: vec![(forge, "Sign in".to_owned())],
                install: Vec::new(),
            }),
            ForgeAccess::SignedIn => {
                let repository = forge.repository(&local.root)?;
                Ok(Connection { forge, repository })
            }
        }
    }

    /// Takes the setting `issues.forges` as it is now, and asks anew if it changed which Forge the
    /// shown host is. A Forge is only asked whether it claims the host when the setting no longer
    /// names one for it.
    fn set(&mut self, settings: Map<String, Value>) -> std::io::Result<()> {
        let Some(host) = self.shown.as_ref().map(|r| r.host.clone()) else {
            self.settings = settings;
            return Ok(());
        };
        let before = self.set_for(&host).map(str::to_owned);
        self.settings = settings;
        let now = match self.set_for(&host) {
            after if after == before.as_deref() => return Ok(()),
            Some(key) => self.keyed(key),
            None => self.choose(&host).ok().map(|chosen| chosen.forge),
        };
        if now.as_ref().map(|f| f.key()) == self.forge.as_ref().map(|f| f.key()) {
            return Ok(());
        }
        self.show(self.shown.clone())
    }

    /// Shows the repository `local`, asking its Forge anew.
    fn show(&mut self, local: Option<Local>) -> std::io::Result<()> {
        self.shown = local;
        self.forge = None;
        self.connection = None;
        self.opened = None;
        self.list()
    }

    /// Asks for the Issues of the repository shown, and sends the view of them. Ready, it opens the
    /// Issue waiting for that.
    fn list(&mut self) -> std::io::Result<()> {
        let label = &self.filter.label;
        let label_title = label.as_deref().map(card::narrowed);
        let mut view = json!({ "state": self.filter.state.name(), "label": label, "labelTitle": label_title });
        let Some(local) = self.shown.clone() else {
            view["status"] = json!(Status::NoRepository);
            view["message"] = "no repository in the Workspace has a remote on a server".into();
            return self.send_view(view);
        };
        view["repo"] = local.id().into();
        view["title"] = title(&local).into();
        view["status"] = json!(Status::Loading);
        view["message"] = format!("Asking {}…", local.host).into();
        self.send(json!({ "view": view }))?;
        view["message"] = Value::Null;
        self.listed = Vec::new();
        let mut ready = false;
        match self.ask(&local) {
            Ok(issues) => {
                ready = true;
                view["status"] = json!(Status::Ready);
                view["count"] = card::count(&issues, self.filter.state).into();
                if let Some(at) = self.at() {
                    view["issues"] = issues.iter().map(|i| card::issue(i, at)).collect();
                }
                self.listed = issues;
            }
            Err(problem) => {
                view["status"] = json!(problem.status);
                view["message"] = problem.message.into();
                view["detail"] = problem.detail.into();
                offer(&mut view, &problem.sign_in, &problem.install);
            }
        }
        self.send_view(view)?;
        let Some(number) = self.pending.take_if(|_| ready) else { return Ok(()) };
        self.send(json!({ "show": number }))?;
        self.open(number)
    }

    /// The Forge keyed `key`, when the Card offers it under `offer` (`signIn` or `install`).
    fn offered(&self, offer: &str, key: &str) -> Option<Rc<dyn Forge>> {
        let offered = self.view[offer].as_array().is_some_and(|offers| offers.iter().any(|o| o["forge"] == key));
        self.keyed(key).filter(|_| offered)
    }

    /// Opens a Terminal signing in to the shown host with the Forge keyed `key`, when the Card offers
    /// that. The command line is the adapter's, never the Card's.
    fn sign_in(&mut self, key: &str) -> std::io::Result<()> {
        let Some((local, forge)) = self.shown.as_ref().zip(self.offered("signIn", key)) else { return Ok(()) };
        let run = forge.sign_in(&local.host);
        self.write("terminal", json!({ "run": run, "id": "sign in" }))
    }

    /// Opens a Terminal installing the CLI of the Forge keyed `key`, when the Card offers that.
    fn install(&mut self, key: &str) -> std::io::Result<()> {
        let Some(forge) = self.offered("install", key) else { return Ok(()) };
        let Install::Run(run) = forge.install() else { return Ok(()) };
        self.write("terminal", json!({ "run": run, "id": "install" }))
    }

    fn send_view(&mut self, view: Value) -> std::io::Result<()> {
        self.view = view.clone();
        self.send(json!({ "view": view }))
    }

    fn ask(&mut self, local: &Local) -> Result<Vec<forge::Issue>, Problem> {
        let connection = match self.connection.take() {
            Some(connection) => connection,
            None => self.connect(local)?,
        };
        let issues = connection.forge.issues(&connection.repository, &self.filter).map_err(|error| {
            let mut problem = Problem::from(error);
            if problem.status == Status::Missing {
                problem.install = vec![(Rc::clone(&connection.forge), "Install".to_owned())];
            }
            problem
        });
        self.connection = Some(connection);
        issues
    }

    /// Asks for Issue `number` of the repository shown, and sends it.
    fn open(&mut self, number: u64) -> std::io::Result<()> {
        let (Some(local), Some(connection)) = (&self.shown, &self.connection) else { return Ok(()) };
        let forge = &connection.forge;
        let at = At { forge: forge.as_ref(), repository: &connection.repository };
        let mut answer = match forge.issue(&connection.repository, number) {
            Ok((issue, discussion)) => {
                let answer = card::opened(&issue, &discussion, at);
                self.opened = Some(issue);
                answer
            }
            Err(e) => json!({ "number": number, "error": e.to_string() }),
        };
        answer["repo"] = local.id().into();
        self.send(json!({ "issue": answer }))
    }

    /// Where the Issues of the repository shown are, once its Forge is ready.
    fn at(&self) -> Option<At<'_>> {
        let connection = self.connection.as_ref()?;
        Some(At { forge: connection.forge.as_ref(), repository: &connection.repository })
    }

    /// Whether you can pick an Issue: the input asks for it, and the command still waits.
    fn picking(&self) -> bool {
        self.asks_pick && self.waited
    }

    /// Takes whether a command waits on the Card, and tells the Card when that starts or ends its
    /// Pick.
    fn set_waited(&mut self, waited: bool) -> std::io::Result<()> {
        let before = self.picking();
        self.waited = waited;
        let now = self.picking();
        if now == before {
            return Ok(());
        }
        self.send(json!({ "pick": now }))
    }

    /// Answers the waiting command with Issue `number`, which closes the Card.
    fn pick(&mut self, number: u64) -> std::io::Result<()> {
        if !self.picking() {
            return Ok(());
        }
        let known = self.listed.iter().chain(&self.opened).find(|i| i.number == number);
        let Some(answer) = known.zip(self.at()).map(|(issue, at)| card::picked(issue, at)) else { return Ok(()) };
        self.write("respond", answer)
    }

    /// Opens Issue `number` of the repository shown in the browser, as its Forge's CLI does.
    fn browse(&mut self, number: u64) -> std::io::Result<()> {
        let Some(connection) = &self.connection else { return Ok(()) };
        let forge = &connection.forge;
        let why = match forge.browse(&connection.repository, number).output() {
            Ok(output) if output.status.success() => return Ok(()),
            Ok(output) => String::from_utf8_lossy(&output.stderr).trim().to_owned(),
            Err(e) => e.to_string(),
        };
        let why = format!("can't open #{number} in the browser: {why}");
        self.send(json!({ "error": why }))
    }

    /// Reads the repositories of `workspace`, and sends them to the Card.
    fn read_repositories(&mut self, workspace: &Value) -> std::io::Result<()> {
        self.repositories = repository::of(workspace);
        let listed: Vec<Value> = self.repositories.iter().map(|r| json!({ "id": r.id(), "name": r.name })).collect();
        self.send(json!({ "repositories": listed }))
    }

    /// The repository shown as the Workspace now has it, else the Workspace root's, else the first.
    fn current(&self, workspace: &Value) -> Option<Local> {
        let shown = self.shown.as_ref().and_then(|shown| {
            let id = shown.id();
            self.repositories.iter().find(|r| r.id().eq_ignore_ascii_case(&id))
        });
        let root = workspace["root"].as_str().unwrap_or_default();
        shown
            .or_else(|| self.repositories.iter().find(|r| r.holds(root)))
            .or_else(|| self.repositories.first())
            .cloned()
    }

    /// Takes the Workspace as it is now. It asks the Forge only when the repository shown is gone.
    fn change_workspace(&mut self, workspace: &Value) -> std::io::Result<()> {
        let before = self.shown.as_ref().map(Local::id);
        self.read_repositories(workspace)?;
        let now = self.current(workspace);
        if now.as_ref().map(Local::id) != before {
            self.pending = None;
            return self.show(now);
        }
        self.shown = now;
        let Some(named) = self.shown.as_ref().map(title) else { return Ok(()) };
        if self.view["title"] == named.as_str() {
            return Ok(());
        }
        let mut view = self.view.clone();
        view["title"] = named.into();
        self.send_view(view)
    }

    /// Shows what `input` asks for, the first time the Workspace and the settings are known.
    fn start(&mut self, input: &Value, workspace: &Value) -> std::io::Result<()> {
        self.read_repositories(workspace)?;
        let field = |key: &str| input.get(key).and_then(Value::as_str).filter(|s| !s.is_empty());
        self.filter.state = field("state").and_then(IssueState::named).unwrap_or(IssueState::Open);
        self.filter.label = field("label").map(str::to_owned);
        let mut local = self.current(workspace);
        if let Some(asked) = field("repo") {
            match self.repositories.iter().find(|r| r.is(asked)) {
                Some(named) => local = Some(named.clone()),
                None => {
                    let why = format!("{asked} isn't a repository of the Workspace");
                    self.send(json!({ "error": why }))?;
                }
            }
        }
        self.pending = input.get("number").and_then(Value::as_u64);
        self.asks_pick = input.get("pick").and_then(Value::as_bool) == Some(true);
        if self.picking() {
            self.send(json!({ "pick": true }))?;
        }
        self.show(local)
    }

    /// Does what the Card's `message` asks.
    fn hear(&mut self, message: &Value, workspace: &Value) -> std::io::Result<()> {
        if let Some(id) = message.get("repo").and_then(Value::as_str) {
            let Some(local) = self.repositories.iter().find(|r| r.id() == id).cloned() else { return Ok(()) };
            // A label and a number are one repository's.
            self.pending = None;
            self.filter.label = None;
            self.show(Some(local))
        } else if let Some(state) = message.get("state").and_then(Value::as_str).and_then(IssueState::named) {
            self.filter.state = state;
            self.list()
        } else if let Some(label) = message.get("label") {
            self.filter.label = label.as_str().map(str::to_owned);
            self.list()
        } else if let Some(number) = message.get("open").and_then(Value::as_u64) {
            self.open(number)
        } else if let Some(number) = message.get("browse").and_then(Value::as_u64) {
            self.browse(number)
        } else if let Some(number) = message.get("pick").and_then(Value::as_u64) {
            self.pick(number)
        } else if let Some(key) = message.get("signIn").and_then(Value::as_str) {
            self.sign_in(key)
        } else if let Some(key) = message.get("install").and_then(Value::as_str) {
            self.install(key)
        } else if let Some(refresh) = message.get("refresh") {
            self.read_repositories(workspace)?;
            self.show(self.current(workspace))?;
            match refresh.get("open").and_then(Value::as_u64) {
                Some(number) => self.open(number),
                None => Ok(()),
            }
        } else {
            Ok(())
        }
    }
}

/// Adds to `view` what the Card offers to fix its problem with: signing in with the Forges of
/// `sign_in`, and installing the CLIs of `install`, or where to read how when yap can't.
fn offer(view: &mut Value, sign_in: &[Offer], install: &[Offer]) {
    let button = |(forge, label): &Offer| json!({ "forge": forge.key(), "label": label });
    let mut add = |key: &str, values: Vec<Value>| {
        if !values.is_empty() {
            view[key] = values.into();
        }
    };
    add("signIn", sign_in.iter().map(button).collect());
    let (mut buttons, mut pages) = (Vec::new(), Vec::new());
    for offer in install {
        match offer.0.install() {
            Install::Run(_) => buttons.push(button(offer)),
            Install::Page(url) => pages.push(url.into()),
        }
    }
    add("install", buttons);
    add("pages", pages);
}

/// The Card's title while it shows `local`.
fn title(local: &Local) -> String {
    format!("Issues · {}", local.name)
}

/// Runs the Backend of the Built-in Plugin `issues` on `input` and `output`, its stdin and stdout,
/// until `input` says the Card closes or ends. It reaches each Issue through one of `forges`, as
/// `cli_forges` gives them.
pub(super) fn run(
    input: impl BufRead + Send + 'static,
    output: impl Write,
    forges: Vec<Box<dyn Forge>>,
) -> std::io::Result<()> {
    let (events, heard) = mpsc::channel();
    std::thread::spawn(move || read(input, &events));
    let mut issues = Issues {
        output,
        forges: forges.into_iter().map(Rc::from).collect(),
        settings: Map::new(),
        repositories: Vec::new(),
        shown: None,
        forge: None,
        connection: None,
        filter: IssueFilter { state: IssueState::Open, label: None },
        view: Value::Null,
        asks_pick: false,
        waited: false,
        listed: Vec::new(),
        opened: None,
        pending: None,
    };
    let (mut opened_with, mut workspace) = (Value::Null, Value::Null);
    let (mut set, mut started) = (false, false);
    for event in heard {
        match event {
            Event::Closed => break,
            Event::Input(input) => opened_with = input,
            Event::Workspace(now) => {
                workspace = now;
                if started {
                    issues.change_workspace(&workspace)?;
                }
            }
            Event::Settings(values) => {
                set = true;
                issues.set(values["forges"].as_object().cloned().unwrap_or_default())?;
            }
            Event::Waiting(waited) => issues.set_waited(waited)?,
            Event::Card(message) if started => issues.hear(&message, &workspace)?,
            Event::Card(_) => {}
            // It may have failed: the Forge's status says what came of it.
            Event::Ended if started => issues.show(issues.shown.clone())?,
            Event::Ended => {}
        }
        // The input is read against the first Workspace, once the settings say which Forge is which.
        if !started && set && !workspace.is_null() {
            started = true;
            issues.start(&opened_with, &workspace)?;
        }
    }
    Ok(())
}

/// Reads the lines yap writes until `closed` or the end of `input`.
fn read(input: impl BufRead, events: &Sender<Event>) {
    for line in input.lines().map_while(Result::ok) {
        let Ok(mut line) = serde_json::from_str::<Value>(&line) else { continue };
        let message = line["message"].take();
        let event = match line["from"].as_str() {
            Some("input") => Event::Input(message),
            Some("workspace") => Event::Workspace(message),
            Some("settings") => Event::Settings(message),
            Some("waiting") => Event::Waiting(message == true),
            Some("card") => Event::Card(message),
            Some("terminal") if message["ended"] == true => Event::Ended,
            Some("closed") => break,
            _ => continue,
        };
        if events.send(event).is_err() {
            return;
        }
    }
    // Best effort: the loop may have ended.
    let _ = events.send(Event::Closed);
}
