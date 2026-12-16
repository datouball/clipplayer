use crate::{err, Result};
use tauri::{
    menu::{CheckMenuItem, MenuBuilder, MenuItem, SubmenuBuilder},
    WebviewWindow,
};

// Native menus stay above the embedded mpv surface, including in fullscreen.
#[tauri::command]
pub fn copy_text(text: String) -> Result<()> {
    arboard::Clipboard::new()
        .map_err(err)?
        .set_text(text)
        .map_err(err)
}

#[derive(serde::Deserialize)]
pub struct Item {
    id: String,
    text: String,
    checked: Option<bool>,
    enabled: Option<bool>,
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
pub enum Entry {
    Action(Item),
    Group { text: String, items: Vec<Item> },
    Separator,
}

fn action(
    window: &WebviewWindow,
    item: Item,
) -> tauri::Result<tauri::menu::MenuItemKind<tauri::Wry>> {
    use tauri::menu::MenuItemKind;
    let id = format!("player:{}", item.id);
    let enabled = item.enabled.unwrap_or(true);
    Ok(if let Some(checked) = item.checked {
        MenuItemKind::Check(CheckMenuItem::with_id(
            window,
            id,
            item.text,
            enabled,
            checked,
            None::<&str>,
        )?)
    } else {
        MenuItemKind::MenuItem(MenuItem::with_id(
            window,
            id,
            item.text,
            enabled,
            None::<&str>,
        )?)
    })
}

#[tauri::command]
pub fn popup(window: WebviewWindow, entries: Vec<Entry>) -> Result<()> {
    let mut menu = MenuBuilder::new(&window);
    for entry in entries {
        menu = match entry {
            Entry::Action(item) => menu.item(&action(&window, item).map_err(err)?),
            Entry::Group { text, items } => {
                let mut group = SubmenuBuilder::new(&window, text);
                for item in items {
                    group = group.item(&action(&window, item).map_err(err)?);
                }
                menu.item(&group.build().map_err(err)?)
            }
            Entry::Separator => menu.separator(),
        };
    }
    window.popup_menu(&menu.build().map_err(err)?).map_err(err)
}
