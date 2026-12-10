//! The app menu: Tauri's standard menus, with yap's items added to them. A new item goes in
//! `build`, and its click is handled by id in `clicked` (#20 adds Open… to File this way).

use tauri::menu::{Menu, MenuItem, MenuItemKind};
use tauri::{AppHandle, Wry};

use crate::update;

/// The id of the item that checks for, installs and restarts into an update.
const UPDATE: &str = "update";

/// The menu, and the update item in it: `None` in a dev build, which never updates.
pub(crate) fn build(app: &AppHandle) -> tauri::Result<(Menu<Wry>, Option<MenuItem<Wry>>)> {
    let menu = Menu::default(app)?;
    let item = if cfg!(debug_assertions) { None } else { Some(add_update_item(app, &menu)?) };
    Ok((menu, item))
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
    // One `if` per item; it becomes a `match` once there are more (#20).
    if id == UPDATE {
        update::clicked(app);
    }
}
