//! The Ciel icons to choose from, for the window, tray and (on Windows) shortcuts. Stored
//! under version 2's setting name.
//!
//! shortcut: the macOS Dock keeps the bundled icon.

use std::sync::LazyLock;

use base64::{Engine, prelude::BASE64_STANDARD};
use ciel_runtime::online::Online;
use dioxus::desktop::{icon_from_memory, tao::window::Icon, trayicon::DioxusTrayIcon};
use serde_json::{Value, json};

const KEY: &str = "brandIcon";

pub struct Choice {
    pub id: &'static str,
    pub label: &'static str,
    /// Its background in the picker.
    pub backdrop: &'static str,
    picture: &'static [u8],
    tray: [&'static [u8]; 3],
}

macro_rules! choices {
    ($(($id:literal, $label:literal, $backdrop:literal)),*) => {
        [$(Choice {
            id: $id,
            label: $label,
            backdrop: $backdrop,
            picture: include_bytes!(concat!("../assets/brand/", $id, ".png")),
            tray: [
                include_bytes!(concat!("../assets/brand/tray-", $id, ".png")),
                include_bytes!(concat!("../assets/brand/tray-", $id, "@2x.png")),
                include_bytes!(concat!("../assets/brand/tray-", $id, "@3x.png")),
            ],
        }),*]
    };
}

/// The first one is the default.
pub const CHOICES: [Choice; 7] = choices!(
    ("snow", "Christmas", "#777780"),
    ("ciel", "Ciel", "#777780"),
    ("festive", "Christmas Ice", "#777780"),
    ("black-on-white-rounded", "Black on white", "#777780"),
    ("white-on-black-rounded", "White on black", "#777780"),
    ("black-transparent", "Black transparent", "#d9d9df"),
    ("white-transparent", "White transparent", "#363640")
);

/// The chosen icon, shared so everything showing it updates.
#[derive(Clone, Copy)]
pub struct AppIcon(pub dioxus::prelude::Signal<&'static str>);

fn choice(id: &str) -> &'static Choice {
    CHOICES.iter().find(|c| c.id == id).unwrap_or(&CHOICES[0])
}

pub fn chosen(online: &Online) -> &'static str {
    let store = online.store();
    let saved = store.desktop.get(KEY).and_then(Value::as_str);
    // Sky was the old name for Ciel.
    let saved = saved.map(|id| if id == "sky" { "ciel" } else { id });
    choice(saved.unwrap_or_default()).id
}

pub fn keep(online: &Online, id: &'static str) {
    let mut store = online.store();
    store.desktop.set(KEY, json!(id));
    if let Err(problem) = store.desktop.save() {
        eprintln!("app icon: {problem:#}");
    }
}

/// The picture as a URL the page can show.
pub fn picture(id: &str) -> &'static str {
    static PICTURES: LazyLock<Vec<String>> = LazyLock::new(|| {
        CHOICES
            .iter()
            .map(|c| {
                format!(
                    "data:image/png;base64,{}",
                    BASE64_STANDARD.encode(c.picture)
                )
            })
            .collect()
    });
    let at = CHOICES.iter().position(|c| c.id == id).unwrap_or(0);
    &PICTURES[at]
}

pub fn window_icon(id: &str) -> Option<Icon> {
    icon_from_memory(choice(id).picture)
        .inspect_err(|problem| eprintln!("window icon: {problem:#}"))
        .ok()
}

/// The tray picture sized for the screen scale.
pub fn tray_icon(id: &str, scale: f64) -> Option<DioxusTrayIcon> {
    // One of the three sizes there are.
    let size = (scale.ceil() as usize).clamp(1, 3);
    icon_from_memory(choice(id).tray[size - 1])
        .inspect_err(|problem| eprintln!("tray icon: {problem:#}"))
        .ok()
}

/// Puts it on the Desktop, Start and taskbar shortcuts. Installers restore the default
/// icon, so this also runs at startup.
#[cfg(windows)]
pub fn show_on_shortcuts(online: &Online, id: &str) {
    let folder = online.profile().join("icons");
    // A unique file name, so Explorer does not keep a cached icon.
    let icon = folder.join(format!("{id}.ico"));
    let shown = std::fs::create_dir_all(&folder)
        .and_then(|()| std::fs::write(&icon, ico(choice(id).picture)))
        .map_err(Into::into)
        .and_then(|()| ciel_platform::shell::shortcut::set_icon(&icon));
    if let Err(problem) = shown {
        eprintln!("shortcut icon: {problem:#}");
    }
}

#[cfg(not(windows))]
pub fn show_on_shortcuts(_online: &Online, _id: &str) {}

/// Wraps a 256 px PNG in an .ico file, which shortcuts need.
#[cfg(any(windows, test))]
fn ico(png: &[u8]) -> Vec<u8> {
    // One image entry: 256x256 (written as 0), 32-bit, its length and offset.
    let mut ico = vec![0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 1, 0, 32, 0];
    ico.extend((png.len() as u32).to_le_bytes());
    ico.extend(22u32.to_le_bytes());
    ico.extend(png);
    ico
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ico_points_past_its_header_to_the_picture() {
        let made = ico(b"picture");
        assert_eq!(made.len(), 22 + 7);
        assert_eq!(&made[18..22], &22u32.to_le_bytes());
        assert_eq!(&made[22..], b"picture");
    }

    #[test]
    fn an_unknown_icon_is_the_usual_one() {
        assert_eq!(choice("old-logo").id, "snow");
        assert!(picture("ciel").starts_with("data:image/png;base64,"));
    }
}
