//! The Backend of the Docker container list, a Built-in Plugin (#32): `yap backend docker`. It asks
//! Docker for its containers every `INTERVAL` and sends them to the Card when they changed (not
//! only the times Docker shows), and runs `docker start`, `stop` and `restart` for the Card's
//! `{"start": [IDs]}` and the like. For `{"shell": ID}` it opens a Terminal running a shell in that
//! container (ADR 0015). When Docker
//! can't be asked, it says why in the Card, `{"error": …}`, and keeps asking.

use std::io::{BufRead, Write};
use std::process::Command;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Duration;

/// How often it asks Docker for the containers.
const INTERVAL: Duration = Duration::from_secs(2);

/// What the Card can ask Docker to do with containers.
const VERBS: [&str; 3] = ["start", "stop", "restart"];

/// What the loop hears.
enum Event {
    /// The Card asked for something.
    Card(serde_json::Value),
    /// An action finished: ask Docker again now.
    Refresh,
    /// The Card is closing.
    Closed,
}

/// Runs the Backend on `input` and `output`, its stdin and stdout, until the Card closes.
pub(super) fn run(input: impl BufRead + Send + 'static, mut output: impl Write) -> std::io::Result<()> {
    let (events, heard) = mpsc::channel();
    let reader = events.clone();
    std::thread::spawn(move || read(input, &reader));
    let mut last = None;
    loop {
        let containers = containers();
        let now = steady(&containers);
        if last.as_ref() != Some(&now) {
            writeln!(output, "{}", serde_json::json!({ "to": "card", "message": containers }))?;
            output.flush()?;
            last = Some(now);
        }
        match heard.recv_timeout(INTERVAL) {
            Ok(Event::Card(message)) => {
                if let Some(id) = shell(&message) {
                    let run = format!("docker exec -it {id} sh");
                    writeln!(output, "{}", serde_json::json!({ "to": "terminal", "message": run }))?;
                    output.flush()?;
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

/// The containers without the times Docker shows, which move on by themselves ("Up 2 hours", "9
/// days ago"): what has to change for the Card to hear of it. The state, health and exit code stay.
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
