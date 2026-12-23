//! The tray icon and menu, and closing the window to the tray.

use ciel_core::player::Repeat;
use ciel_runtime::{Runtime, online::Online};
use dioxus::desktop::{
    WindowCloseBehaviour,
    trayicon::{
        DioxusTray, MouseButton, MouseButtonState, TrayIconEvent, init_tray_icon,
        menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu},
    },
    use_tray_icon_event_handler, use_tray_menu_event_handler, window,
};
use dioxus::prelude::*;

use crate::i18n::tr;
use crate::{
    app_icon::{self, AppIcon},
    state::{Heard, use_runtime},
};

/// Uses version 2's setting name.
pub const CLOSE_TO_TRAY: &str = "closeToTray";
/// Menu headers longer than this are cut.
const LONGEST: usize = 48;

/// What the menu shows.
#[derive(Clone, PartialEq, Default)]
struct Shown {
    header: Option<String>,
    playing: bool,
    has_next: bool,
    shuffle: bool,
    repeat: Repeat,
    muted: bool,
}

pub fn closes_to_tray(online: &Online) -> bool {
    online.desktop_switch(CLOSE_TO_TRAY).unwrap_or(true)
}

/// Whether closing the window hides it or ends Ciel.
pub fn set_close_to_tray(on: bool) {
    window().set_close_behavior(if on {
        WindowCloseBehaviour::WindowHides
    } else {
        WindowCloseBehaviour::WindowCloses
    });
}

fn come_forward() {
    let window = window();
    window.set_minimized(false);
    window.set_visible(true);
    window.set_focus();
}

fn header(title: &str, artist: &str) -> String {
    let both = match artist.is_empty() {
        true => title.to_owned(),
        false => format!("{title} — {artist}"),
    };
    let both = match both.chars().count() > LONGEST {
        true => both.chars().take(LONGEST - 1).chain(['…']).collect(),
        false => both,
    };
    // A single `&` would underline the next letter.
    both.replace('&', "&&")
}

fn menu(shown: &Shown) -> Menu {
    let has = shown.header.is_some();
    let item = |id: &str, text: &str, on: bool| MenuItem::with_id(id, text, on, None);
    let check =
        |id: &str, text: &str, checked: bool| CheckMenuItem::with_id(id, text, true, checked, None);
    let menu = Menu::new();
    let add = |part: &dyn IsMenuItem| {
        if let Err(problem) = menu.append(part) {
            eprintln!("tray: {problem}");
        }
    };
    if let Some(header) = &shown.header {
        add(&item("song", header, false));
        add(&PredefinedMenuItem::separator());
    }
    add(&item(
        "toggle",
        if shown.playing {
            tr("Pause")
        } else {
            tr("Play")
        },
        has,
    ));
    add(&item("previous", tr("Previous"), has));
    add(&item("next", tr("Next"), shown.has_next));
    add(&PredefinedMenuItem::separator());
    add(&check("shuffle", tr("Shuffle"), shown.shuffle));
    let repeat = Submenu::new(tr("Repeat"), true);
    for (id, text, mode) in [
        ("repeat-off", tr("Off"), Repeat::Off),
        ("repeat-all", tr("Repeat All"), Repeat::All),
        ("repeat-one", tr("Repeat One"), Repeat::One),
    ] {
        if let Err(problem) = repeat.append(&check(id, text, shown.repeat == mode)) {
            eprintln!("tray: {problem}");
        }
    }
    add(&repeat);
    add(&check("mute", tr("Mute"), shown.muted));
    add(&PredefinedMenuItem::separator());
    add(&item("open", tr("Open Ciel"), true));
    add(&PredefinedMenuItem::separator());
    add(&item("quit", tr("Quit Ciel"), true));
    menu
}

fn choose(runtime: &Runtime, id: &str) {
    let now = runtime.snapshot().now;
    match id {
        "toggle" => runtime.player().play_pause(),
        "previous" => runtime.back(),
        "next" => runtime.next(),
        "shuffle" => runtime.toggle_shuffle(),
        "mute" => runtime.player().mute(),
        "open" => come_forward(),
        "quit" => {
            set_close_to_tray(false);
            window().close();
        }
        _ => {
            // Repeat cycles off, all, one, so press until it matches.
            let order = [Repeat::Off, Repeat::All, Repeat::One];
            let wanted = match id {
                "repeat-off" => 0,
                "repeat-all" => 1,
                "repeat-one" => 2,
                _ => return,
            };
            let at = order
                .iter()
                .position(|mode| *mode == now.repeat)
                .unwrap_or(0);
            for _ in 0..(wanted + order.len() - at) % order.len() {
                runtime.cycle_repeat();
            }
        }
    }
}

pub fn use_tray() {
    let runtime = use_runtime();
    let heard = use_context::<Heard>();
    let AppIcon(icon) = use_context();
    let tray = use_hook(|| {
        set_close_to_tray(closes_to_tray(runtime.online()));
        let icon = app_icon::tray_icon(*icon.peek(), window().scale_factor());
        init_tray_icon(menu(&Shown::default()), icon)
    });
    follow_icon(&tray);
    let shown = use_memo(move || {
        let now = heard.now.read();
        let (entries, at) = &*heard.queue.read();
        Shown {
            header: now
                .track
                .as_ref()
                .map(|t| header(&t.title, &t.artist_line())),
            playing: now.playing,
            has_next: at + 1 < entries.len() || now.repeat == Repeat::All,
            shuffle: now.shuffle,
            repeat: now.repeat,
            muted: now.muted,
        }
    });
    use_effect(move || {
        let shown = shown.read();
        tray.set_menu(Some(Box::new(menu(&shown))));
        let tip = shown.header.clone().unwrap_or_else(|| "Ciel".to_owned());
        if let Err(problem) = tray.set_tooltip(Some(tip)) {
            eprintln!("tray: {problem}");
        }
    });
    use_tray_menu_event_handler(move |event| choose(&runtime, &event.id.0));
    use_tray_icon_event_handler(|event| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            come_forward();
        }
    });
}

/// Applies the chosen icon to the window, tray and shortcuts (skipped for the default
/// when already there).
fn follow_icon(tray: &DioxusTray) {
    let runtime = use_runtime();
    let AppIcon(icon) = use_context();
    let tray = tray.clone();
    let mut first = use_hook(|| CopyValue::new(true));
    use_effect(move || {
        let id = icon();
        let window = window();
        app_icon::show_on_window(&window.window, id);
        if let Err(problem) = tray.set_icon(app_icon::tray_icon(id, window.scale_factor())) {
            eprintln!("tray icon: {problem}");
        }
        let usual = id == app_icon::CHOICES[0].id;
        if !*first.peek() || !usual {
            app_icon::show_on_shortcuts(runtime.online(), id);
        }
        first.set(false);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_headers_are_cut_and_ampersands_kept() {
        assert_eq!(header("Simon & Garfunkel", ""), "Simon && Garfunkel");
        let long = header(&"x".repeat(80), "y");
        assert_eq!(long.chars().count(), LONGEST);
        assert!(long.ends_with('…'));
    }
}
