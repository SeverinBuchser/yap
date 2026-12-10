//! The Backend of the Docker container list, a Built-in Plugin (#32): `yap backend docker`. It asks
//! Docker for its containers every `INTERVAL` and sends them to the Card when they changed (not
//! only the times Docker shows), and runs `docker start`, `stop` and `restart` for the Card's
//! `{"start": [IDs]}` and the like. It finds the richest shell each running container has, which
//! the Card hears as the container's `Shell`, and for `{"shell": ID}` opens a Terminal running it
//! there (ADR 0015). When Docker can't be asked, it says why in the Card, `{"error": …}`, and keeps
//! asking.

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How often it asks Docker for the containers.
const INTERVAL: Duration = Duration::from_secs(2);

/// What the Card can ask Docker to do with containers.
const VERBS: [&str; 3] = ["start", "stop", "restart"];

/// The shells a container may have, the richest first: a Terminal opens the first it has. fish is
/// not among them: what you paste from elsewhere is written for a POSIX shell.
const SHELLS: [&str; 4] = ["zsh", "bash", "ash", "sh"];

/// What it knows of a running container's shell, by container ID.
#[derive(Clone, Copy)]
enum Shell {
    /// It's being asked.
    Asking,
    /// The richest it has.
    Found(&'static str),
    /// It has none, as a container built from a single program has.
    None,
}

/// The containers' shells, as far as they have been asked.
type Shells = Arc<Mutex<HashMap<String, Shell>>>;

/// What the loop hears.
enum Event {
    /// The Card asked for something.
    Card(serde_json::Value),
    /// An action finished, or a container's shell was found: ask Docker again now.
    Refresh,
    /// Open a Terminal running this command line.
    Terminal(String),
    /// The Card is closing.
    Closed,
}

/// Runs the Backend on `input` and `output`, its stdin and stdout, until the Card closes.
pub(super) fn run(input: impl BufRead + Send + 'static, mut output: impl Write) -> std::io::Result<()> {
    let (events, heard) = mpsc::channel();
    let reader = events.clone();
    std::thread::spawn(move || read(input, &reader));
    let shells = Shells::default();
    let mut last = None;
    loop {
        let mut containers = containers();
        ask_shells(&containers, &shells, &events);
        add_shells(&mut containers, &shells);
        let now = steady(&containers);
        if last.as_ref() != Some(&now) {
            writeln!(output, "{}", serde_json::json!({ "to": "card", "message": containers }))?;
            output.flush()?;
            last = Some(now);
        }
        match heard.recv_timeout(INTERVAL) {
            Ok(Event::Card(message)) => {
                if let Some(id) = shell(&message).map(str::to_owned) {
                    let events = events.clone();
                    // Asked again, not looked up: the Card may name it by its name, and it may have
                    // changed since.
                    std::thread::spawn(move || {
                        if let Some(shell) = richest_shell(&id) {
                            // Best effort: the loop may have ended.
                            let _ = events.send(Event::Terminal(format!("docker exec -it {id} {shell}")));
                        }
                    });
                } else if let Some((verb, ids)) = action(&message) {
                    let events = events.clone();
                    // Stopping a container can take seconds: the list goes on meanwhile.
                    std::thread::spawn(move || {
                        act(verb, &ids);
                        // Best effort: the loop may have ended.
                        let _ = events.send(Event::Refresh);
                    });
                }
            }
            Ok(Event::Terminal(run)) => {
                writeln!(output, "{}", serde_json::json!({ "to": "terminal", "message": run }))?;
                output.flush()?;
            }
            Ok(Event::Refresh) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Event::Closed) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}

/// Reads the lines yap writes until `closed` or the end of `input`.
fn read(input: impl BufRead, events: &Sender<Event>) {
    for line in input.lines().map_while(Result::ok) {
        let Ok(line) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
        let event = match line["from"].as_str() {
            Some("card") => Event::Card(line["message"].clone()),
            Some("closed") => break,
            // Its input, and what the command line says, ask nothing of it.
            _ => continue,
        };
        if events.send(event).is_err() {
            return;
        }
    }
    // Best effort: the loop may have ended.
    let _ = events.send(Event::Closed);
}

/// The containers `docker ps -a` lists, each as Docker gives it, or `{"error": …}` saying why it
/// can't be asked.
fn containers() -> serde_json::Value {
    let output = match Command::new("docker").args(["ps", "-a", "--format", "{{json .}}"]).output() {
        Ok(output) => output,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return serde_json::json!({ "error": "Docker isn't installed: yap can't find the docker command" });
        }
        Err(e) => return serde_json::json!({ "error": format!("can't run docker: {e}") }),
    };
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return serde_json::json!({ "error": format!("Docker can't list the containers: is it running?\n\n{said}") });
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let list: Vec<serde_json::Value> = text.lines().filter_map(|line| serde_json::from_str(line).ok()).collect();
    serde_json::Value::Array(list)
}

/// Asks each running container in `containers` that hasn't been asked for its richest shell, each
/// in a thread of its own, and refreshes the list once it's known. A container keeps its shells
/// while it's stopped, so it is asked once.
fn ask_shells(containers: &serde_json::Value, shells: &Shells, events: &Sender<Event>) {
    let running = containers.as_array().into_iter().flatten().filter(|c| c["State"] == "running");
    for id in running.filter_map(|c| c["ID"].as_str()) {
        {
            let mut known = shells.lock().unwrap_or_else(|e| e.into_inner());
            if known.contains_key(id) {
                continue;
            }
            known.insert(id.to_owned(), Shell::Asking);
        }
        let (id, shells, events) = (id.to_owned(), Arc::clone(shells), events.clone());
        std::thread::spawn(move || {
            let shell = richest_shell(&id).map_or(Shell::None, Shell::Found);
            shells.lock().unwrap_or_else(|e| e.into_inner()).insert(id, shell);
            if matches!(shell, Shell::Found(_)) {
                // Best effort: the loop may have ended.
                let _ = events.send(Event::Refresh);
            }
        });
    }
}

/// Gives each running container in `containers` whose shell is known its `Shell`.
fn add_shells(containers: &mut serde_json::Value, shells: &Shells) {
    let known = shells.lock().unwrap_or_else(|e| e.into_inner());
    for container in containers.as_array_mut().into_iter().flatten() {
        if container["State"] != "running" {
            continue;
        }
        let Some(Shell::Found(shell)) = container["ID"].as_str().and_then(|id| known.get(id)) else { continue };
        if let Some(container) = container.as_object_mut() {
            container.insert("Shell".to_owned(), (*shell).into());
        }
    }
}

/// The richest of `SHELLS` that container `id` has: the first that runs there. `None` when it has
/// none, or can't be asked.
fn richest_shell(id: &str) -> Option<&'static str> {
    SHELLS.into_iter().find(|shell| {
        Command::new("docker")
            .args(["exec", id, shell, "-c", "exit"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    })
}

/// The lists Docker gives as one comma-separated string in an order that can change from one
/// `docker ps` to the next.
const UNORDERED: [&str; 3] = ["Networks", "Mounts", "Labels"];

/// The containers without the times Docker shows, which move on by themselves ("Up 2 hours", "9
/// days ago"), and with the `UNORDERED` lists sorted: what has to change for the Card to hear of
/// it. The state, health and exit code stay.
fn steady(containers: &serde_json::Value) -> serde_json::Value {
    let mut steady = containers.clone();
    for container in steady.as_array_mut().into_iter().flatten().filter_map(serde_json::Value::as_object_mut) {
        container.remove("RunningFor");
        if let Some(status) = container.get("Status").and_then(serde_json::Value::as_str) {
            // "Exited (0) 2 days ago" is "Exited (0)", "Up 2 hours (healthy)" is "Up (healthy)".
            let first = status.split_whitespace().next().unwrap_or_default();
            let marks =
                status.split('(').skip(1).filter_map(|rest| rest.split_once(')')).map(|(mark, _)| format!(" ({mark})"));
            let status = std::iter::once(first.to_owned()).chain(marks).collect::<String>();
            container.insert("Status".to_owned(), status.into());
        }
        for key in UNORDERED {
            if let Some(list) = container.get(key).and_then(serde_json::Value::as_str) {
                let mut items: Vec<&str> = list.split(',').collect();
                items.sort_unstable();
                container.insert(key.to_owned(), items.join(",").into());
            }
        }
    }
    steady
}

/// What the Card's `message` asks: a verb of `VERBS` and the containers, by ID or name. `None` for
/// anything else, or for a container that could pass for an option.
fn action(message: &serde_json::Value) -> Option<(&'static str, Vec<String>)> {
    let object = message.as_object()?;
    let verb = VERBS.into_iter().find(|verb| object.contains_key(*verb))?;
    let ids: Vec<String> = object[verb].as_array()?.iter().filter_map(|id| id.as_str().map(str::to_owned)).collect();
    (!ids.is_empty() && ids.iter().all(|id| named(id))).then_some((verb, ids))
}

/// The container the Card's `{"shell": ID}` asks a shell in, by ID or name. `None` for anything
/// else, or for one that could pass for an option or say more than a name on a command line.
fn shell(message: &serde_json::Value) -> Option<&str> {
    message.get("shell")?.as_str().filter(|id| named(id))
}

/// Whether `id` is a container's ID or name as Docker makes them: it starts with a letter or digit
/// and holds only those and `_`, `.` and `-`. Anything else could be an option, or more than one
/// word on a command line.
fn named(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

/// Runs `docker verb ids`. Best effort: the list shows what came of it.
fn act(verb: &str, ids: &[String]) {
    match Command::new("docker").arg(verb).args(ids).output() {
        Ok(output) if !output.status.success() => {
            eprintln!("yap: docker {verb} failed: {}", String::from_utf8_lossy(&output.stderr).trim());
        }
        Ok(_) => {}
        Err(e) => eprintln!("yap: can't run docker {verb}: {e}"),
    }
}
