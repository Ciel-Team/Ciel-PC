//! The Ciel icons to choose from, for the window, tray and (on Windows) shortcuts. Stored
//! under version 2's setting name.
//!
//! shortcut: the macOS Dock keeps the bundled icon.

use std::sync::LazyLock;

use base64::{Engine, prelude::BASE64_STANDARD};
use ciel_runtime::online::Online;
use dioxus::desktop::{
    tao::window::{Icon, Window},
    trayicon::DioxusTrayIcon,
};
use serde_json::{Value, json};

const KEY: &str = "brandIcon";

pub struct Choice {
    pub id: &'static str,
    pub label: &'static str,
    /// Its background in the picker.
    pub backdrop: &'static str,
    picture: &'static [u8],
}

macro_rules! choices {
    ($(($id:literal, $label:literal, $backdrop:literal)),*) => {
        [$(Choice {
            id: $id,
            label: $label,
            backdrop: $backdrop,
            picture: include_bytes!(concat!("../assets/brand/", $id, ".png")),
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

/// Gives the window its icon at the sizes Windows draws: it shrinks a large one roughly.
pub fn show_on_window(window: &Window, id: &str) {
    #[cfg(windows)]
    {
        use dioxus::desktop::tao::platform::windows::WindowExtWindows;
        let sized = |points: f64| window_icon(id, (points * window.scale_factor()).round() as u32);
        window.set_window_icon(sized(16.0));
        // Twice what the taskbar draws, which halves cleanly.
        window.set_taskbar_icon(sized(48.0));
    }
    #[cfg(not(windows))]
    window.set_window_icon(window_icon(id, 256));
}

/// The picture's pixels at `size` square, scaled down with care.
fn pixels(id: &str, size: u32) -> Option<Vec<u8>> {
    let art = image::load_from_memory(choice(id).picture)
        .inspect_err(|problem| eprintln!("app icon: {problem}"))
        .ok()?;
    Some(crate::ico::scaled(&art, size).into_raw())
}

fn window_icon(id: &str, size: u32) -> Option<Icon> {
    Icon::from_rgba(pixels(id, size)?, size, size)
        .inspect_err(|problem| eprintln!("window icon: {problem}"))
        .ok()
}

/// The tray picture, at exactly the size the screen draws it.
pub fn tray_icon(id: &str, scale: f64) -> Option<DioxusTrayIcon> {
    let size = (16.0 * scale).round() as u32;
    DioxusTrayIcon::from_rgba(pixels(id, size)?, size, size)
        .inspect_err(|problem| eprintln!("tray icon: {problem}"))
        .ok()
}

/// Puts it on the Desktop, Start and taskbar shortcuts and in the volume mixer. Installers
/// restore the program's own icon, so this also runs at startup.
#[cfg(windows)]
pub fn show_on_shortcuts(online: &Online, id: &str) {
    let folder = online.profile().join("icons");
    // A unique file name, so Explorer does not keep a cached icon.
    let icon = folder.join(format!("{id}-sizes.ico"));
    let shown = image::load_from_memory(choice(id).picture)
        .and_then(|art| crate::ico::ico(&art))
        .map_err(Into::into)
        .and_then(|file| {
            std::fs::create_dir_all(&folder)?;
            std::fs::write(&icon, file)?;
            if let Err(problem) = ciel_platform::exclusive::mixer_icon(&icon) {
                eprintln!("mixer icon: {problem:#}");
            }
            ciel_platform::shell::shortcut::set_icon(&icon)
        });
    if let Err(problem) = shown {
        eprintln!("shortcut icon: {problem:#}");
    }
}

#[cfg(not(windows))]
pub fn show_on_shortcuts(_online: &Online, _id: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_icon_is_the_usual_one() {
        assert_eq!(choice("old-logo").id, "snow");
        assert!(picture("ciel").starts_with("data:image/png;base64,"));
    }
}
