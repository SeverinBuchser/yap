//! The Backend of the History, a Built-in Plugin (ADR 0016): `yap backend history`. It reads git for
//! its Card, but only in the checkouts of its window's Workspace, which yap tells it in
//! `{"from":"workspace"}` lines. Its input, `{root, path, commit}`, all optional, says which checkout,
//! narrowed to which file, with which commit selected, and so does `{"show": {root, path, commit}}`
//! from the command line (`yap plugin send history …`), and the input of its Action on a Viewer
//! (`{"from":"action"}`, ADR 0017); the Card asks
//! for another with `{"show": {root, path}}`. It sends the Card the checkouts, `{"places": […]}`, and what it shows,
//! `{"log": {root, path, commits, working, branch}}`, again every `INTERVAL` when it changed, and
//! answers `{"files": {root, hash}}` and `{"diff": {root, hash, path, change}}` with the same key.
//! What can't be read is said in the answer, `{"error": …}`.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Duration;

use serde_json::{Value, json};

use crate::history::{Commit, CommitFile};
use crate::place::{Change, Place};

/// How often the History looks for new commits and Changes.
const INTERVAL: Duration = Duration::from_secs(4);

/// What the Card names the uncommitted Changes by, in place of a commit's hash.
const WORKING: &str = "working";

/// The largest side of a diff it sends, in bytes: a Card's message is about 1 MB at most, and a
/// diff of a bigger file can't be read beside the Session anyway.
const MAX_DIFF_SIDE: usize = 400_000;

/// What the loop hears.
enum Event {
    /// The input the Card was opened with.
    Input(Value),
    /// The Workspace of the Card's window, now.
    Workspace(Value),
    /// The Card asked for something.
    Card(Value),
    /// The command line, or the History's Action, asked to show something: `{root, path, commit}`.
    Show(Value),
    /// The Card is closing.
    Closed,
}

/// What the History shows: a checkout, narrowed to a file or not.
#[derive(Clone, PartialEq)]
struct Showing {
    place: Place,
    path: Option<String>,
}

/// Runs the Backend on `input` and `output`, its stdin and stdout, until the Card closes.
pub(super) fn run(input: impl BufRead + Send + 'static, mut output: impl Write) -> std::io::Result<()> {
    let (events, heard) = mpsc::channel();
    std::thread::spawn(move || read(input, &events));
    let mut send = |message: Value| -> std::io::Result<()> {
        writeln!(output, "{}", json!({ "to": "card", "message": message }))?;
        output.flush()
    };
    let (mut opened_with, mut places): (Option<Value>, Option<Vec<Place>>) = (None, None);
    let mut workspace = Value::Null;
    let mut showing: Option<Showing> = None;
    let mut last_log: Option<Value> = None;
    loop {
        let event = match heard.recv_timeout(INTERVAL) {
            Ok(event) => Some(event),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        };
        match event {
            Some(Event::Closed) => return Ok(()),
            Some(Event::Input(input)) => opened_with = Some(input),
            Some(Event::Workspace(now_workspace)) => {
                workspace = now_workspace;
                let now = checkouts(&workspace);
                send(json!({ "places": places_message(&workspace) }))?;
                // The first Workspace is what the input is read against.
                if places.is_none() {
                    let input = opened_with.take().unwrap_or(Value::Null);
                    match open(&input, &workspace, &now) {
                        Ok((first, commit)) => {
                            send(json!({ "show": showing_message(&first, commit.as_deref()) }))?;
                            showing = Some(first);
                        }
                        Err(why) => send(json!({ "error": why }))?,
                    }
                } else if let Some(gone) = showing.take_if(|s| !now.iter().any(|p| p.root() == s.place.root())) {
                    // A checkout that left the Workspace isn't read any more.
                    send(json!({ "error": format!("{} left the Workspace", gone.place.root().display()) }))?;
                }
                places = Some(now);
                last_log = None;
            }
            Some(Event::Show(asked)) => {
                let Some(known) = &places else { continue };
                match open(&asked, &workspace, known) {
                    Ok((now, commit)) => {
                        send(json!({ "show": showing_message(&now, commit.as_deref()) }))?;
                        showing = Some(now);
                        last_log = None;
                    }
                    Err(why) => send(json!({ "error": why }))?,
                }
            }
            Some(Event::Card(message)) => {
                let Some(known) = &places else { continue };
                if let Some(show) = message.get("show") {
                    match place_of(known, show.get("root")) {
                        Ok(place) => {
                            let path = show.get("path").and_then(Value::as_str).filter(|p| !p.is_empty());
                            showing = Some(Showing { place, path: path.map(str::to_owned) });
                            last_log = None;
                        }
                        Err(why) => send(json!({ "error": why }))?,
                    }
                } else if let Some(asked) = message.get("files") {
                    send(json!({ "files": files(known, asked) }))?;
                } else if let Some(asked) = message.get("diff") {
                    send(json!({ "diff": diff(known, asked) }))?;
                }
            }
            None => {}
        }
        if let Some(shown) = &showing {
            let log = log(shown);
            if last_log.as_ref() != Some(&log) {
                send(json!({ "log": log }))?;
                last_log = Some(log);
            }
        }
    }
}

/// Reads the lines yap writes until `closed` or the end of `input`.
fn read(input: impl BufRead, events: &Sender<Event>) {
    for line in input.lines().map_while(Result::ok) {
        let Ok(line) = serde_json::from_str::<Value>(&line) else { continue };
        let event = match line["from"].as_str() {
            Some("input") => Event::Input(line["message"].clone()),
            Some("workspace") => Event::Workspace(line["message"].clone()),
            Some("card") => Event::Card(line["message"].clone()),
            Some("command") => match line["message"].get("show") {
                Some(show) => Event::Show(show.clone()),
                None => continue,
            },
            Some("action") => Event::Show(line["message"].clone()),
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

/// The checkouts of the Workspace yap said, the ones in git: the only folders it reads.
fn checkouts(workspace: &Value) -> Vec<Place> {
    let places = workspace["places"].as_array().into_iter().flatten();
    let in_git = places.filter(|p| p["git"] == true).filter_map(|p| p["root"].as_str());
    in_git.filter_map(|root| Place::at(Path::new(root)).ok()).filter(Place::in_git).collect()
}

/// The checkouts as the Card lists them: each one's root, name and Badges, and whether it's the
/// Workspace root's, whose References need not say where they are.
fn places_message(workspace: &Value) -> Vec<Value> {
    let places = workspace["places"].as_array().into_iter().flatten().filter(|p| p["git"] == true);
    let top = &workspace["root"];
    places
        .map(|p| json!({ "root": p["root"], "name": p["name"], "badges": p["badges"], "workspaceRoot": p["root"] == *top }))
        .collect()
}

/// The checkout of `places` whose root the Card named, or why there's none.
fn place_of(places: &[Place], root: Option<&Value>) -> Result<Place, String> {
    let root = root.and_then(Value::as_str).ok_or("the Card named no checkout")?;
    places
        .iter()
        .find(|p| p.root() == Path::new(root))
        .cloned()
        .ok_or_else(|| format!("{root} isn't a checkout in the Workspace"))
}

/// What the input asks to show, read against the Workspace: a checkout, narrowed to a file, and the
/// commit to select, by its full hash. Without a checkout, it's the one holding the path, else the
/// Workspace root's. A relative path is in the checkout, or without one in the Workspace root.
fn open(input: &Value, workspace: &Value, places: &[Place]) -> Result<(Showing, Option<String>), String> {
    let field = |key: &str| input.get(key).and_then(Value::as_str).filter(|s| !s.is_empty());
    let workspace_root = PathBuf::from(workspace["root"].as_str().unwrap_or_default());
    let named = field("root").map(|root| place_of(places, Some(&Value::from(root)))).transpose()?;
    let (place, path) = match field("path") {
        Some(path) => {
            let full = match (&named, Path::new(path).is_absolute()) {
                (_, true) => PathBuf::from(path),
                (Some(place), false) => place.root().join(path),
                (None, false) => workspace_root.join(path),
            };
            let full = resolved(&full);
            let place = match named {
                Some(place) => place,
                // The innermost checkout holding it: a submodule's, not its parent's.
                None => places
                    .iter()
                    .filter(|p| full.starts_with(p.root()))
                    .max_by_key(|p| p.root().as_os_str().len())
                    .cloned()
                    .ok_or_else(|| format!("{} isn't in a checkout of the Workspace", full.display()))?,
            };
            let inside = full
                .strip_prefix(place.root())
                .map_err(|_| format!("{} isn't in the checkout {}", full.display(), place.root().display()))?;
            let inside = inside.to_string_lossy().into_owned();
            (place, Some(inside).filter(|p| !p.is_empty()))
        }
        None => {
            let place = named.or_else(|| places.first().cloned());
            let place = place.ok_or_else(|| {
                format!("{} isn't in a git repository, so it has no History", workspace_root.display())
            })?;
            (place, None)
        }
    };
    let commit = field("commit").map(|name| place.commit(name)).transpose().map_err(|e| e.to_string())?;
    Ok((Showing { place, path }, commit))
}

/// `full` with links resolved in the part of it that exists: the file may be gone (the History of a
/// deleted file).
fn resolved(full: &Path) -> PathBuf {
    let mut existing = full;
    let mut rest = Vec::new();
    while !existing.exists() {
        let (Some(name), Some(parent)) = (existing.file_name(), existing.parent()) else { return full.to_path_buf() };
        rest.push(name);
        existing = parent;
    }
    let mut resolved = existing.canonicalize().unwrap_or_else(|_| existing.to_path_buf());
    for part in rest.into_iter().rev() {
        resolved.push(part);
    }
    resolved
}

/// What the Card is told it shows: the checkout's root, the file, and the commit to select.
fn showing_message(showing: &Showing, commit: Option<&str>) -> Value {
    json!({ "root": showing.place.root(), "path": showing.path, "commit": commit })
}

/// The commits of what's shown, its uncommitted Changes and its branch, or why they can't be read.
fn log(showing: &Showing) -> Value {
    let place = &showing.place;
    let read = || -> Result<Value, String> {
        let commits = place.log(showing.path.as_deref()).map_err(|e| e.to_string())?;
        let working = place.uncommitted().map_err(|e| e.to_string())?;
        Ok(json!({
            "commits": commits.into_iter().map(commit_json).collect::<Vec<_>>(),
            "working": working.into_iter().map(file_json).collect::<Vec<_>>(),
            "branch": place.branch(),
        }))
    };
    let mut log = read().unwrap_or_else(|why| json!({ "error": why }));
    log["root"] = json!(place.root());
    log["path"] = json!(showing.path);
    log
}

/// The files a commit changed, or the uncommitted Changes for `working`, with the question's root and
/// hash, or why they can't be read.
fn files(places: &[Place], asked: &Value) -> Value {
    let hash = asked["hash"].as_str().unwrap_or_default();
    let read = || -> Result<Value, String> {
        let place = place_of(places, asked.get("root"))?;
        let files = match hash {
            WORKING => place.uncommitted(),
            hash => place.commit_files(hash),
        };
        Ok(json!(files.map_err(|e| e.to_string())?.into_iter().map(file_json).collect::<Vec<_>>()))
    };
    let mut answer = json!({ "root": asked["root"], "hash": hash });
    match read() {
        Ok(files) => answer["files"] = files,
        Err(why) => answer["error"] = why.into(),
    }
    answer
}

/// A file's two sides, `originalText` before and `text` after a commit (or the uncommitted Change),
/// and whether it's binary, with the question's root, hash and path, or why they can't be read.
fn diff(places: &[Place], asked: &Value) -> Value {
    let (hash, path) = (asked["hash"].as_str().unwrap_or_default(), asked["path"].as_str().unwrap_or_default());
    let change = asked["change"].as_str().unwrap_or_default();
    let read = || -> Result<(Vec<u8>, Vec<u8>), String> {
        let place = place_of(places, asked.get("root"))?;
        let err = |e: crate::place::PlaceError| e.to_string();
        Ok(match hash {
            WORKING => {
                let after = if change == "deleted" { Vec::new() } else { place.read(path).map_err(err)? };
                (place.original(path).map_err(err)?.unwrap_or_default(), after)
            }
            hash => {
                let before = if change == "added" { None } else { place.read_before(hash, path).map_err(err)? };
                let after = if change == "deleted" { None } else { place.read_at(hash, path).map_err(err)? };
                (before.unwrap_or_default(), after.unwrap_or_default())
            }
        })
    };
    let mut answer = json!({ "root": asked["root"], "hash": hash, "path": path });
    match read() {
        Ok((before, after)) if binary(&before) || binary(&after) => answer["binary"] = true.into(),
        Ok((before, after)) if before.len().max(after.len()) > MAX_DIFF_SIDE => {
            answer["error"] = "Too large to show a diff here".into();
        }
        Ok((before, after)) => {
            answer["binary"] = false.into();
            answer["originalText"] = String::from_utf8_lossy(&before).into();
            answer["text"] = String::from_utf8_lossy(&after).into();
        }
        Err(why) => answer["error"] = why.into(),
    }
    answer
}

/// Whether `bytes` look binary: a NUL byte near the start, as git decides.
fn binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8000).any(|b| *b == 0)
}

fn commit_json(c: Commit) -> Value {
    json!({
        "hash": c.hash, "short": c.short, "author": c.author, "date": c.date,
        "subject": c.subject, "body": c.body, "refs": c.refs, "root": c.root,
    })
}

fn file_json(f: CommitFile) -> Value {
    let change = match f.change {
        Change::Added => "added",
        Change::Modified => "modified",
        Change::Deleted => "deleted",
    };
    json!({ "path": f.path, "change": change, "lines": f.lines })
}
