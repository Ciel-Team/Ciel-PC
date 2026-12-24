//! The tray icon and what it opens, and closing the window to the tray.
//!
//! Windows and macOS show a card drawn like the old desktop app's. Linux reports no clicks on
//! a tray icon, so it keeps a menu.

mod card;
mod glyph;
mod lists;
mod popup;
mod style;

use ciel_core::player::Repeat;
use ciel_runtime::{Runtime, online::Online};
use dioxus::desktop::{
    DesktopContext, WindowCloseBehaviour, app,
    tao::event::{Event, WindowEvent},
    trayicon::{
        DioxusTray, MouseButton, MouseButtonState, TrayIconEvent, init_tray_icon,
        menu::{
            CheckMenuItem, ContextMenu, IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu,
        },
    },
    use_tray_icon_event_handler, use_tray_menu_event_handler, use_wry_event_handler, window,
};
use dioxus::prelude::*;

pub use popup::TrayPopup;
use popup::{Press, Space, TrayAsked};

use crate::i18n::tr;
use crate::{
    app_icon::{self, AppIcon},
    state::{Heard, use_runtime},
};

/// Uses version 2's setting name.
pub const CLOSE_TO_TRAY: &str = "closeToTray";
/// Menu headers longer than this are cut.
const LONGEST: usize = 48;
#[cfg(windows)]
const HINTED: &str = "trayHintShown";
/// The song in the icon's tooltip is cut at this.
const TIP: usize = 96;

/// What the menu shows.
#[derive(Clone, PartialEq, Default)]
struct Shown {
    header: Option<String>,
    tip: String,
    playing: bool,
    has_next: bool,
    shuffle: bool,
    repeat: Repeat,
    muted: bool,
}

pub fn closes_to_tray(online: &Online) -> bool {
    online.desktop_switch(CLOSE_TO_TRAY).unwrap_or(true)
}

/// Ends Ciel, whichever of its windows are open.
pub fn quit() {
    app().shutdown();
}

/// The title bar's close button.
pub fn close_window(online: &Online) {
    if !closes_to_tray(online) {
        return quit();
    }
    window().window.set_visible(false);
    hint(online);
}

/// Once, on Windows: says that closing the window left Ciel playing beside the clock.
fn hint(online: &Online) {
    #[cfg(windows)]
    if online.desktop_switch(HINTED) != Some(true)
        && let Some(tray) = dioxus::prelude::try_consume_context::<DioxusTray>()
    {
        ciel_platform::shell::tray::balloon(
            tray.window_handle() as isize,
            // The tray library numbers its icons from 1, and Ciel has one.
            1,
            tr("Ciel is still running"),
            tr(
                "Music keeps playing. Click the tray icon to bring Ciel back, or right-click it to quit.",
            ),
        );
        online.keep_desktop_switch(HINTED, true);
    }
    #[cfg(not(windows))]
    let _ = online;
}

fn come_forward(window: &DesktopContext) {
    window.window.set_minimized(false);
    window.window.set_visible(true);
    window.window.set_focus();
}

fn cut(text: &str, longest: usize) -> String {
    match text.chars().count() > longest {
        true => text.chars().take(longest - 1).chain(['…']).collect(),
        false => text.to_owned(),
    }
}

fn both(title: &str, artist: &str) -> String {
    match artist.is_empty() {
        true => title.to_owned(),
        false => format!("{title} — {artist}"),
    }
}

/// The Linux menu's first line.
fn header(title: &str, artist: &str) -> String {
    // A single `&` would underline the next letter.
    cut(&both(title, artist), LONGEST).replace('&', "&&")
}

/// What the pointer resting on the icon reads.
fn tooltip(song: Option<(&str, &str)>) -> String {
    match song.filter(|(title, _)| !title.is_empty()) {
        Some((title, artist)) => format!("{} • Ciel", cut(&both(title, artist), TIP)),
        None => "Ciel".to_owned(),
    }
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
        "open" => come_forward(&window()),
        "quit" => quit(),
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
    let mut asked = use_signal(|| None::<Press>);
    use_context_provider(move || TrayAsked(asked));
    let menus = cfg!(target_os = "linux");
    let tray = use_hook(|| {
        // Closing only hides: `close_window` and the handler below decide whether to end.
        window().set_close_behavior(WindowCloseBehaviour::WindowHides);
        let icon = app_icon::tray_icon(*icon.peek(), window().scale_factor());
        let tray = init_tray_icon(menu(&Shown::default()), icon);
        if !menus {
            tray.set_menu(None::<Box<dyn ContextMenu>>);
        }
        tray
    });
    follow_icon(&tray);
    let shown = use_memo(move || {
        let now = heard.now.read();
        let (entries, at) = &*heard.queue.read();
        let song = now
            .track
            .as_ref()
            .map(|t| (t.title.as_str(), t.artist_line()));
        Shown {
            header: song.as_ref().map(|(title, artist)| header(title, artist)),
            tip: tooltip(
                song.as_ref()
                    .map(|(title, artist)| (*title, artist.as_str())),
            ),
            playing: now.playing,
            has_next: at + 1 < entries.len() || now.repeat == Repeat::All,
            shuffle: now.shuffle,
            repeat: now.repeat,
            muted: now.muted,
        }
    });
    use_effect(move || {
        let shown = shown.read();
        if menus {
            tray.set_menu(Some(Box::new(menu(&shown))));
        }
        if let Err(problem) = tray.set_tooltip(Some(&shown.tip)) {
            eprintln!("tray: {problem}");
        }
    });
    let main = use_hook(window);
    let online = runtime.online().clone();
    let id = main.window.id();
    use_wry_event_handler(move |event, _| {
        if let Event::WindowEvent {
            window_id,
            event: WindowEvent::CloseRequested,
            ..
        } = event
            && *window_id == id
        {
            match closes_to_tray(&online) {
                true => hint(&online),
                false => quit(),
            }
        }
    });
    use_tray_menu_event_handler(move |event| choose(&runtime, &event.id.0));
    use_tray_icon_event_handler(move |event| {
        let TrayIconEvent::Click {
            button,
            button_state: MouseButtonState::Up,
            rect,
            ..
        } = event
        else {
            return;
        };
        let for_card = match cfg!(target_os = "macos") {
            true => MouseButton::Left,
            false => MouseButton::Right,
        };
        let turn = asked.peek().map_or(1, |press| press.turn.wrapping_add(1));
        if *button == for_card {
            let icon = Some(Space {
                x: rect.position.x,
                y: rect.position.y,
                width: rect.size.width.into(),
                height: rect.size.height.into(),
            });
            asked.set(Some(Press { turn, icon }));
        } else if *button == MouseButton::Left {
            if asked.peek().is_some() {
                asked.set(Some(Press { turn, icon: None }));
            }
            come_forward(&main);
        }
    });
}

/// Applies the chosen icon to the window, tray, shortcuts and volume mixer.
fn follow_icon(tray: &DioxusTray) {
    let runtime = use_runtime();
    let AppIcon(icon) = use_context();
    let tray = tray.clone();
    use_effect(move || {
        let id = icon();
        let window = window();
        app_icon::show_on_window(&window.window, id);
        if let Err(problem) = tray.set_icon(app_icon::tray_icon(id, window.scale_factor())) {
            eprintln!("tray icon: {problem}");
        }
        app_icon::show_on_shortcuts(runtime.online(), id);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tooltip_names_the_song_and_ciel() {
        assert_eq!(tooltip(Some(("Song", "A & B"))), "Song — A & B • Ciel");
        assert_eq!(tooltip(Some(("Song", ""))), "Song • Ciel");
        assert_eq!(tooltip(Some(("", ""))), "Ciel");
        assert_eq!(tooltip(None), "Ciel");
        let long = tooltip(Some((&"x".repeat(200), "")));
        assert_eq!(long.chars().count(), TIP + " • Ciel".chars().count());
    }

    #[test]
    fn long_headers_are_cut_and_ampersands_kept() {
        assert_eq!(header("Simon & Garfunkel", ""), "Simon && Garfunkel");
        let long = header(&"x".repeat(80), "y");
        assert_eq!(long.chars().count(), LONGEST);
        assert!(long.ends_with('…'));
    }
}
