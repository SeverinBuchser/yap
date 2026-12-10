//! The app menu: on macOS Tauri's standard menus, with yap's items added to them; on Linux a menu bar
//! in each window with only the File menu (#26). A new item goes in `build`, and its click is
//! handled by id in `clicked`.

use tauri::menu::{Menu, MenuItem, MenuItemKind, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Wry};

use crate::{update, windows};

/// The id of the item that checks for, installs and restarts into an update.
const UPDATE: &str = "update";

/// The id of the item that asks which folder or Workspace file to open in a window.
const OPEN: &str = "open";
/// The id of the item that asks which file to open: a Workspace file as a Workspace, any other as a
/// Viewer.
const OPEN_FILE: &str = "open-file";
/// The id of the item that adds a folder to the Workspace file.
const ADD_FOLDER: &str = "add-folder";
/// The id of the item that saves the Workspace as a Workspace file.
const SAVE_AS: &str = "save-as";
/// The ids of the items that close the Card with Focus, and the window (#33).
const CLOSE_CARD: &str = "close-card";
const CLOSE_WINDOW: &str = "close-window";

/// The shortcuts, written as for macOS: ⌘O, ⇧⌘O, ⇧⌘S. On Linux plain Ctrl is the Terminal's, so ⌘
/// is Ctrl+Shift and ⇧⌘ adds Alt, as everywhere in yap (`ui/js/keys.js`).
#[cfg(target_os = "macos")]
const KEYS: [&str; 3] = ["Cmd+O", "Cmd+Shift+O", "Cmd+Shift+S"];
#[cfg(not(target_os = "macos"))]
const KEYS: [&str; 3] = ["Ctrl+Shift+O", "Ctrl+Shift+Alt+O", "Ctrl+Shift+Alt+S"];

/// The menu, and the update item in it: `None` in a dev build, which never updates, and on Linux,
/// where the update is offered in the window's notice.
pub(crate) fn build(app: &AppHandle) -> tauri::Result<(Menu<Wry>, Option<MenuItem<Wry>>)> {
    if !cfg!(target_os = "macos") {
        let file = Submenu::with_id(app, "file", "File", true)?;
        add_file_items(app, &file)?;
        file.append(&PredefinedMenuItem::quit(app, None)?)?;
        return Ok((Menu::with_items(app, &[&file])?, None));
    }
    let menu = Menu::default(app)?;
    for kind in menu.items()? {
        let MenuItemKind::Submenu(submenu) = kind else { continue };
        drop_close_window(&submenu)?;
        if submenu.text()? == "File" {
            add_file_items(app, &submenu)?;
            add_close_items(app, &submenu)?;
        }
    }
    let item = if cfg!(debug_assertions) { None } else { Some(add_update_item(app, &menu)?) };
    Ok((menu, item))
}

/// Puts yap's items first in the File menu (#26).
fn add_file_items(app: &AppHandle, file: &Submenu<Wry>) -> tauri::Result<()> {
    let items = [
        MenuItem::with_id(app, OPEN, "Open…", true, Some(KEYS[0]))?,
        MenuItem::with_id(app, OPEN_FILE, "Open File…", true, Some(KEYS[1]))?,
        MenuItem::with_id(app, ADD_FOLDER, "Add Folder to Workspace…", true, None::<&str>)?,
        MenuItem::with_id(app, SAVE_AS, "Save Workspace As…", true, Some(KEYS[2]))?,
    ];
    let separator = PredefinedMenuItem::separator(app)?;
    let mut at = 0;
    for (i, item) in items.iter().enumerate() {
        // Opening, then the Workspace file.
        if i == 2 {
            file.insert(&PredefinedMenuItem::separator(app)?, at)?;
            at += 1;
        }
        file.insert(item, at)?;
        at += 1;
    }
    file.insert(&separator, at)
}

/// Takes Tauri's Close Window out of `submenu`: it has ⌘W, which closes a Card (#33).
fn drop_close_window(submenu: &Submenu<Wry>) -> tauri::Result<()> {
    for kind in submenu.items()? {
        if let MenuItemKind::Predefined(item) = &kind
            && item.text()? == "Close Window"
        {
            submenu.remove(item)?;
        }
    }
    Ok(())
}

/// Puts Close Card (⌘W), which the page does, and Close Window (⇧⌘W) last in the File menu (#33).
/// On Linux the page takes both keys, as it does yap's other shortcuts.
fn add_close_items(app: &AppHandle, file: &Submenu<Wry>) -> tauri::Result<()> {
    file.append(&PredefinedMenuItem::separator(app)?)?;
    file.append(&MenuItem::with_id(app, CLOSE_CARD, "Close Card", true, Some("Cmd+W"))?)?;
    file.append(&MenuItem::with_id(app, CLOSE_WINDOW, "Close Window", true, Some("Cmd+Shift+W"))?)
}

/// Puts the update item in the app menu (the first one, yap's), under About.
fn add_update_item(app: &AppHandle, menu: &Menu<Wry>) -> tauri::Result<MenuItem<Wry>> {
    let item = MenuItem::with_id(app, UPDATE, yap_core::update::Status::default().label(), true, None::<&str>)?;
    if let Some(MenuItemKind::Submenu(yap)) = menu.items()?.into_iter().next() {
        yap.insert(&item, 1)?;
    }
    Ok(item)
}

/// Does what the menu item with `id` is for.
pub(crate) fn clicked(app: &AppHandle, id: &str) {
    match id {
        UPDATE => update::clicked(app),
        OPEN => windows::open_dialog(app),
        OPEN_FILE => windows::open_file_dialog(app),
        ADD_FOLDER => windows::add_folder_dialog(app),
        SAVE_AS => windows::save_as_dialog(app),
        CLOSE_CARD => windows::close_card(app),
        CLOSE_WINDOW => windows::close_front(app),
        _ => {}
    }
}
