//! The mini player: a small always-on-top window shown while the main one is hidden.

mod controls;
mod panel;

use std::{path::Path, time::Duration};

use ciel_core::pictures::sized;
use dioxus::{
    desktop::{
        DesktopContext, LogicalPosition, LogicalSize, Window, WindowBuilder, WindowConfig, window,
    },
    prelude::*,
};

use self::{
    controls::{Header, Levels, Progress, Transport},
    panel::{Lines, QueueList},
};
use super::{lcd::use_art, small_window};
use crate::i18n::tr;
use crate::{
    app_icon, icons,
    panel::Side,
    state::{Heard, use_runtime},
    style,
};

const WIDTH: f64 = 420.0;
const HEIGHT: f64 = 198.0;
/// With Up Next or the lyrics above the controls.
const TALL: f64 = 428.0;

#[derive(Clone, Copy)]
pub struct MiniMode {
    pub open: Signal<bool>,
    /// Where the small window was last, for the next time.
    pub at: Signal<Option<(f64, f64)>>,
}

impl MiniMode {
    pub fn open(mut self) {
        self.open.set(true);
    }

    /// Puts it away and brings Ciel's window back.
    fn close(mut self, main: &DesktopContext) {
        self.open.set(false);
        main.window.set_visible(true);
        main.window.set_focus();
    }
}

/// Ciel's own window, which the small one hides and brings back.
#[derive(Clone)]
struct Main(DesktopContext);

#[component]
pub fn Mini() -> Element {
    let mode = use_context::<MiniMode>();
    match (mode.open)() {
        true => rsx! { Desk {} },
        false => rsx! {},
    }
}

#[component]
fn Desk() -> Element {
    let mode = use_context::<MiniMode>();
    let profile = use_runtime().online().profile().to_owned();
    // Read here, because inside the mini player `window()` is the mini one.
    let Main(main) = use_context_provider(|| Main(window()));
    let config = config(&main, *mode.at.peek(), &profile);
    rsx! {
        Window { config, onclose: move |()| mode.close(&main), Small {} }
    }
}

fn config(main: &DesktopContext, at: Option<(f64, f64)>, profile: &Path) -> WindowConfig {
    // The first time, the bottom right of the main screen.
    let corner = || {
        let screen = main.window.primary_monitor()?;
        let scale = screen.scale_factor();
        let size = screen.size().to_logical::<f64>(scale);
        let origin = screen.position().to_logical::<f64>(scale);
        // shortcut: the window library has no work area; 48 px clears the taskbar.
        Some((
            origin.x + size.width - WIDTH - 24.0,
            origin.y + size.height - HEIGHT - 72.0,
        ))
    };
    let mut frame = WindowBuilder::new()
        .with_title(tr("Ciel Mini Player"))
        .with_inner_size(LogicalSize::new(WIDTH, HEIGHT))
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top(true)
        .with_resizable(false)
        .with_maximizable(false);
    if let Some((x, y)) = at.or_else(corner) {
        frame = frame.with_position(LogicalPosition::new(x, y));
    }
    #[cfg(windows)]
    {
        use dioxus::desktop::tao::platform::windows::WindowBuilderExtWindows;
        frame = frame.with_skip_taskbar(true).with_undecorated_shadow(false);
    }
    let page = format!(
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <title>Ciel Mini Player</title><style>{}</style><script>{}</script></head>\
         <body><div id=\"root\"></div></body></html>",
        style::MINI,
        icons::SCRIPT
    );
    small_window(frame, page, profile)
}

/// Where the small window is, in the screen's logical pixels.
fn place(window: &DesktopContext) -> Option<(f64, f64)> {
    let at = window.window.outer_position().ok()?;
    let at = at.to_logical::<f64>(window.window.scale_factor());
    Some((at.x, at.y))
}

/// Makes the window taller or shorter, keeping its bottom edge in place.
fn resize(height: f64) {
    let small = window();
    let held = small.window.inner_size();
    let held = held.to_logical::<f64>(small.window.scale_factor()).height;
    if let Some((x, y)) = place(&small) {
        small
            .window
            .set_outer_position(LogicalPosition::new(x, (y + held - height).max(0.0)));
    }
    small.window.set_inner_size(LogicalSize::new(WIDTH, height));
}

/// A press on a control should not move the window.
fn keep(event: MouseEvent) {
    event.stop_propagation();
}

#[component]
fn Small() -> Element {
    let Main(main) = use_context();
    let now = use_context::<Heard>().now.read().clone();
    let art = use_art();
    // Hide the main window once this one is up.
    use_hook(move || main.window.set_visible(false));
    let mut failed = use_signal(String::new);
    let Drawer {
        open,
        shown,
        tall,
        revealed,
        toggle,
    } = use_drawer();
    let artwork = art()
        .map(|address| sized(&address, 544))
        .filter(|address| *address != failed());
    let cover = artwork
        .clone()
        .unwrap_or_else(|| app_icon::picture("black-on-white-rounded").to_owned());
    let expanded = if tall() { "fixed-viewport" } else { "" };
    rsx! {
        main { class: "mini {expanded}", class: if revealed() { "is-expanded" },
            onmousedown: move |_| window().drag(),
            if let Some(address) = artwork.clone() {
                img { class: "mini-backdrop", src: "{address}", alt: "", draggable: false, referrerpolicy: "no-referrer" }
            }
            div { class: "mini-shade" }
            if let Some(side) = shown() {
                for side in [side] {
                    div { key: "{side == Side::UpNext}",
                        class: if open().is_some() { "mini-panel-wrap is-open" } else { "mini-panel-wrap is-closing" },
                        onmousedown: keep,
                        match side {
                            Side::UpNext => rsx! { QueueList {} },
                            Side::Lyrics => rsx! { Lines {} },
                        }
                    }
                }
            }
            div { class: "mini-content",
                div { class: "mini-cover",
                    img { src: "{cover}", draggable: false, referrerpolicy: "no-referrer",
                        alt: if artwork.is_some() { tr("Album artwork") } else { "Ciel" },
                        onerror: move |_| {
                            if let Some(address) = artwork.clone() {
                                failed.set(address);
                            }
                        },
                    }
                }
                div { class: "mini-controls",
                    Header { title: now.title(), artist: now.artist() }
                    Progress { position: now.position, duration: now.duration }
                    Transport { playing: now.playing, none: now.track.is_none() }
                    Levels {
                        volume: if now.muted { 0.0 } else { now.volume },
                        open: open(),
                        onpanel: toggle,
                    }
                }
            }
        }
    }
}

/// The panel above the controls, and the window made taller to hold it.
#[derive(Clone, Copy)]
struct Drawer {
    /// The panel asked for.
    open: Signal<Option<Side>>,
    /// The panel on screen, which stays a moment after it is closed.
    shown: Signal<Option<Side>>,
    /// The window is tall only while a panel is on screen.
    tall: Signal<bool>,
    /// How much of the tall window is uncovered.
    revealed: Signal<bool>,
    toggle: Callback<Side>,
}

fn use_drawer() -> Drawer {
    let mut open = use_signal(|| None::<Side>);
    let mut shown = use_signal(|| None::<Side>);
    let mut tall = use_signal(|| false);
    let mut revealed = use_signal(|| false);
    let mut turns = use_signal(|| 0_u32);
    let toggle = use_callback(move |to: Side| {
        let next = (*open.peek() != Some(to)).then_some(to);
        open.set(next);
        turns += 1;
        let turn = *turns.peek();
        if next.is_some() {
            shown.set(next);
            if !*tall.peek() {
                resize(TALL);
                tall.set(true);
            }
        }
        spawn(async move {
            // Let the taller window draw one frame before uncovering it.
            tokio::time::sleep(Duration::from_millis(30)).await;
            if *turns.peek() != turn {
                return;
            }
            revealed.set(next.is_some());
            if next.is_none() {
                tokio::time::sleep(Duration::from_millis(280)).await;
                if *turns.peek() == turn {
                    shown.set(None);
                    tall.set(false);
                    resize(HEIGHT);
                }
            }
        });
    });
    Drawer {
        open,
        shown,
        tall,
        revealed,
        toggle,
    }
}
