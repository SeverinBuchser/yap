//! The app menu: Tauri's standard menus, with yap's items added to them. A new item goes in
//! `build`, and its click is handled by id in `clicked`.

use tauri::menu::{Menu, MenuItem, MenuItemKind, PredefinedMenuItem};
use tauri::{AppHandle, Wry};

use crate::{update, windows};

/// The id of the item that checks for, installs and restarts into an update.
const UPDATE: &str = "update";

/// The id of the item that asks which folder or Workspace file to open in a window.
const OPEN: &str = "open";

/// The menu, and the update item in it: `None` in a dev build, which never updates.
pub(crate) fn build(app: &AppHandle) -> tauri::Result<(Menu<Wry>, Option<MenuItem<Wry>>)> {
    let menu = Menu::default(app)?;
    add_open_item(app, &menu)?;
    let item = if cfg!(debug_assertions) { None } else { Some(add_update_item(app, &menu)?) };
    Ok((menu, item))
}

/// Puts Open… (⌘O) first in the File menu.
fn add_open_item(app: &AppHandle, menu: &Menu<Wry>) -> tauri::Result<()> {
    let item = MenuItem::with_id(app, OPEN, "Open…", true, Some("CmdOrCtrl+O"))?;
    for kind in menu.items()? {
        let MenuItemKind::Submenu(submenu) = kind else { continue };
        if submenu.text()? == "File" {
            submenu.insert(&item, 0)?;
            submenu.insert(&PredefinedMenuItem::separator(app)?, 1)?;
        }
    }
    Ok(())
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
        _ => {}
    }
}
