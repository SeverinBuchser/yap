//! The window: the Tauri commands the page calls to open a Session, send it input and resize it.
//! The Session's output streams to the page as raw bytes over a Tauri `Channel`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, State};

use yap_core::{Program, Session, Size};

/// The open Sessions, by the id the page knows them by.
#[derive(Default)]
struct Sessions {
    next_id: AtomicU32,
    open: Mutex<HashMap<u32, Arc<Session>>>,
}

impl Sessions {
    /// Session `id`, taken out of the map so the lock is held only for the lookup.
    fn get(&self, id: u32) -> Result<Arc<Session>, String> {
        let open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        open.get(&id).cloned().ok_or_else(|| format!("there is no Session {id}"))
    }
}

/// Starts the app and blocks until it quits.
pub(crate) fn run() {
    let result = tauri::Builder::default()
        .manage(Sessions::default())
        .invoke_handler(tauri::generate_handler![open_session, write_session, resize_session])
        .run(tauri::generate_context!());
    if let Err(e) = result {
        eprintln!("yap: can't start the app: {e}");
        std::process::exit(1);
    }
}

/// Opens a Session running the user's login shell in a grid of `rows` by `cols`, and returns its
/// id. Output goes to `output` as raw bytes. yap has one window with one Session for now, so it
/// quits when the shell exits, as closing the last tab would.
#[tauri::command]
async fn open_session(
    app: AppHandle,
    sessions: State<'_, Sessions>,
    rows: u16,
    cols: u16,
    output: Channel<InvokeResponseBody>,
) -> Result<u32, String> {
    let session = Session::start(
        &Program::login_shell(),
        Size { rows, cols },
        // Raw bytes, not JSON: Claude Code redraws often, and xterm.js reassembles UTF-8 split
        // across chunks itself.
        move |bytes| {
            // Best effort: the page is gone only while the app is quitting.
            let _ = output.send(InvokeResponseBody::Raw(bytes.to_vec()));
        },
        move |_code| app.exit(0),
    )
    .map_err(|e| e.to_string())?;
    let id = sessions.next_id.fetch_add(1, Ordering::Relaxed);
    sessions.open.lock().unwrap_or_else(|e| e.into_inner()).insert(id, Arc::new(session));
    Ok(id)
}

/// Sends what the user typed or pasted to Session `id`. `binary` input (some mouse reports)
/// carries one byte per character, as xterm.js's `onBinary` gives it.
///
/// Sync, so commands run in the order the page sent them: async ones may overtake each other and
/// scramble fast typing. It doesn't block, because `Session::write` only queues.
#[tauri::command]
fn write_session(sessions: State<'_, Sessions>, id: u32, data: String, binary: bool) -> Result<(), String> {
    let bytes: Vec<u8> = if binary {
        // Each char is one byte by xterm.js's contract; truncating is what it expects.
        data.chars().map(|c| c as u8).collect()
    } else {
        data.into_bytes()
    };
    sessions.get(id)?.write(&bytes).map_err(|e| e.to_string())
}

/// Tells Session `id` the page now fits `rows` by `cols`.
#[tauri::command]
fn resize_session(sessions: State<'_, Sessions>, id: u32, rows: u16, cols: u16) -> Result<(), String> {
    sessions.get(id)?.resize(Size { rows, cols }).map_err(|e| e.to_string())
}
