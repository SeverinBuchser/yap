//! The CLI's side of the endpoint (ADR 0005): what `yap open`, `yap history` and `yap terminal`
//! send to the app, and what they make of its answer.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;

/// Why a command got no answer from the app.
#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    /// The connection to the app broke, or never opened.
    #[error("lost connection to the yap app: {0}")]
    Lost(io::Error),
    /// The connection closed with no answer, as when you quit yap while an Agent waited.
    #[error("the yap app quit before it answered")]
    AppQuit,
    /// The app refused the command, saying why.
    #[error("{0}")]
    Refused(String),
}

/// Posts `body` (JSON) to `path` on the app listening on `port`, over `stream`, and returns what
/// the command prints when it succeeds: nothing, or a Reply. Blocks for as long as the app holds
/// the request, which is until you reply when the command waits.
pub fn post(stream: &mut TcpStream, port: u16, path: &str, body: &str) -> Result<String, ClientError> {
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let mut response = String::new();
    stream.write_all(request.as_bytes()).map_err(ClientError::Lost)?;
    // The app had the request: a connection that breaks now went with the app.
    stream.read_to_string(&mut response).map_err(|_| ClientError::AppQuit)?;
    let (head, answer) = response.split_once("\r\n\r\n").unwrap_or((&response, ""));
    match head.split(' ').nth(1).and_then(|s| s.parse::<u16>().ok()) {
        Some(200) => Ok(answer.to_owned()),
        Some(_) => Err(ClientError::Refused(answer.to_owned())),
        None => Err(ClientError::AppQuit),
    }
}

/// Tells the app listening on `port` that `yap update` installed `version`, so its menu offers the
/// restart. `Err` when no app listens, which is fine: the next launch runs the new version.
pub fn notify_updated(port: u16, version: &str) -> Result<(), ClientError> {
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).map_err(ClientError::Lost)?;
    post(&mut stream, port, "/updated", &serde_json::json!({ "version": version }).to_string()).map(drop)
}

/// What a command waiting on a Plugin's Card hears before it ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginSignal {
    /// The Card opened; `id` names it to `plugin_message`.
    Opened(u64),
    /// The Plugin sent a message.
    Message(serde_json::Value),
}

/// How a Plugin's Card ended, for the command waiting on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginEnd {
    /// The Plugin responded.
    Response(serde_json::Value),
    /// You closed the Card without a response.
    Closed,
    /// You replied in the Card's reply bar (ADR 0016): the Reply, as `yap open --wait` prints it.
    Reply(serde_json::Value),
}

/// Posts `body` (JSON) to `/plugin/open` with `wait` set, over `stream`, and calls `on` with each
/// signal until the Card ends. `Err(AppQuit)` when the stream stops without an ending, as when you
/// quit yap, so quitting can be told from closing the Card.
pub fn open_plugin(
    stream: &mut TcpStream,
    port: u16,
    body: &str,
    mut on: impl FnMut(PluginSignal),
) -> Result<PluginEnd, ClientError> {
    let request = format!(
        "POST /plugin/open HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).map_err(ClientError::Lost)?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).map_err(|_| ClientError::AppQuit)?;
    let status = line.split(' ').nth(1).and_then(|s| s.parse::<u16>().ok()).ok_or(ClientError::AppQuit)?;
    // The head's other lines, up to the blank one.
    loop {
        line.clear();
        reader.read_line(&mut line).map_err(|_| ClientError::AppQuit)?;
        if line.trim().is_empty() {
            break;
        }
    }
    if status != 200 {
        let mut answer = String::new();
        reader.read_to_string(&mut answer).map_err(|_| ClientError::AppQuit)?;
        return Err(ClientError::Refused(answer));
    }
    loop {
        line.clear();
        if reader.read_line(&mut line).map_err(|_| ClientError::AppQuit)? == 0 {
            return Err(ClientError::AppQuit);
        }
        // A blank line only shows the app is still there.
        let Ok(event) = serde_json::from_str::<serde_json::Value>(line.trim()) else { continue };
        match event["kind"].as_str() {
            Some("opened") => {
                let id =
                    event["id"].as_u64().ok_or_else(|| ClientError::Refused("the app sent no Card id".to_owned()))?;
                on(PluginSignal::Opened(id));
            }
            Some("message") => on(PluginSignal::Message(event["message"].clone())),
            Some("response") => return Ok(PluginEnd::Response(event["response"].clone())),
            Some("closed") => return Ok(PluginEnd::Closed),
            Some("reply") => return Ok(PluginEnd::Reply(event["reply"].clone())),
            _ => {}
        }
    }
}

/// Sends `message` to the Plugin of the Card `id`, which a command waits on, through the app listening
/// on `port`.
pub fn plugin_message(port: u16, id: u64, message: &serde_json::Value) -> Result<(), ClientError> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).map_err(ClientError::Lost)?;
    let body = serde_json::json!({ "id": id, "message": message });
    post(&mut stream, port, "/plugin/message", &body.to_string()).map(drop)
}
