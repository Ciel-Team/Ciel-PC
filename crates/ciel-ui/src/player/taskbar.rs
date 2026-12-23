//! The mini player on the Windows taskbar: a window that never takes keyboard focus,
//! placed over the taskbar.

use std::{path::Path, time::Duration};

use ciel_core::{pictures::sized, player::Repeat};
use ciel_platform::shell::screen::{self, Screen};
use dioxus::{
    desktop::{
        DesktopContext, LogicalSize, Window, WindowBuilder, WindowConfig,
        tao::{
            dpi::PhysicalPosition,
            platform::windows::{WindowBuilderExtWindows, WindowExtWindows},
        },
        window,
    },
    prelude::*,
};

use super::{lcd::use_art, small_window};
use crate::i18n::tr;
use crate::state::{Heard, use_runtime};

/// Uses version 2's setting name.
pub const TASKBAR: &str = "taskbarPlaybackControls";
const WIDTH: f64 = 278.0;
const TALLEST: f64 = 36.0;
const MARGIN: f64 = 4.0;
/// Room for the clock and the tray.
const CLOCK: f64 = 220.0;
const BARS: std::ops::RangeInclusive<f64> = 20.0..=120.0;

/// Whether it is turned on in Settings.
#[derive(Clone, Copy)]
pub struct TaskbarOn(pub Signal<bool>);

/// Ciel's own window, which the widget brings back.
#[derive(Clone)]
struct Main(DesktopContext);

#[component]
pub fn Taskbar() -> Element {
    let TaskbarOn(on) = use_context();
    match on() {
        true => rsx! { Held {} },
        false => rsx! {},
    }
}

#[component]
fn Held() -> Element {
    let profile = use_runtime().online().profile().to_owned();
    // Taken here: inside the small window, `window()` is the small one.
    use_context_provider(|| Main(window()));
    let config = config(&profile);
    rsx! {
        Window { config, onclose: move |()| {}, Strip {} }
    }
}

const NOTE: &str = "M12 3v10.55A4 4 0 1 0 14 17V7h4V3z";

const CSS: &str = r#"
* { box-sizing: border-box; }
:root { color-scheme: dark; font-family: "Segoe UI", sans-serif; }
html, body, #root { margin: 0; width: 100%; height: 100%; background: transparent; overflow: hidden; }
#root { display: flex; align-items: center; user-select: none; }
.widget { width: 100%; height: 100%; display: flex; align-items: center; gap: 5px; padding: 2px 6px; color: #fff; text-shadow: 0 1px 2px #0009; }
button { border: 0; background: transparent; color: inherit; font: inherit; text-shadow: inherit; display: grid; place-items: center; padding: 0; cursor: pointer; border-radius: 6px; }
button:hover { background: #ffffff25; }
button:disabled { opacity: .45; cursor: default; }
svg { width: 16px; height: 16px; fill: currentColor; }
.cover { width: 26px; height: 26px; flex: 0 0 26px; overflow: hidden; }
.cover img { width: 100%; height: 100%; object-fit: cover; }
.track { flex: 1; min-width: 0; text-align: left; display: flex; flex-direction: column; align-items: stretch; justify-content: center; height: 100%; padding: 0 3px; }
.title, .artist { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; line-height: 14px; }
.title { font-size: 12px; font-weight: 600; }
.artist { font-size: 10px; opacity: .72; }
.transport { width: 26px; height: 25px; flex: 0 0 26px; }
.play { border-radius: 50%; }
@media (prefers-color-scheme: light) {
  :root { color-scheme: light; }
  .widget { color: #202020; text-shadow: 0 1px 2px #fff9; }
  button:hover { background: #00000014; }
}
"#;

fn config(profile: &Path) -> WindowConfig {
    let frame = WindowBuilder::new()
        .with_title(tr("Ciel Taskbar Player"))
        .with_inner_size(LogicalSize::new(WIDTH, TALLEST))
        // Out of sight until it is put on the bar.
        .with_position(PhysicalPosition::new(-9999, -9999))
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top(true)
        .with_resizable(false)
        .with_maximizable(false)
        .with_focused(false)
        .with_skip_taskbar(true)
        .with_undecorated_shadow(false);
    let page = format!(
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <title>Ciel Taskbar Player</title><style>{CSS}</style></head>\
         <body><div id=\"root\"></div></body></html>"
    );
    small_window(frame, page, profile)
}

/// Where it goes and its maximum height, in screen pixels; `None` without a normal bottom
/// taskbar.
fn spot(on: &Screen, centred: bool) -> Option<(i32, i32, f64)> {
    let scale = f64::from(on.scale);
    let real = |length: f64| (length * scale).round() as i32;
    let bar = f64::from(on.all.bottom() - on.free.bottom()) / scale;
    if !BARS.contains(&bar) {
        return None;
    }
    let high = TALLEST.min(bar - MARGIN);
    // Centred taskbar icons leave the left side free.
    let x = match centred {
        true => on.all.x + real(MARGIN),
        false => on.all.right() - real(WIDTH + CLOCK + MARGIN),
    };
    let y = on.free.bottom() + real((bar - high) / 2.0);
    Some((x, y, high))
}

/// Puts it on the taskbar, or hides it while a game or film is full screen.
fn place() {
    let small = window();
    let spot = match screen::is_covered() {
        true => None,
        false => spot(&screen::screen(None), screen::is_centred()),
    };
    small.window.set_visible(spot.is_some());
    if let Some((x, y, high)) = spot {
        small.window.set_inner_size(LogicalSize::new(WIDTH, high));
        small.window.set_outer_position(PhysicalPosition::new(x, y));
        let handle = small.window.hwnd();
        screen::keep_out_of_the_way(handle);
        screen::lift(handle);
    }
}

fn open(main: &DesktopContext) {
    main.window.set_minimized(false);
    main.window.set_visible(true);
    main.window.set_focus();
}

#[component]
fn Strip() -> Element {
    let Main(main) = use_context();
    let TaskbarOn(mut on) = use_context();
    let runtime = use_runtime();
    let now = use_context::<Heard>().now.read().clone();
    use_future(|| async {
        loop {
            place();
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    });
    let (title, artist) = (now.title(), now.artist());
    let both: Vec<&str> = [&title, &artist]
        .into_iter()
        .filter(|s| !s.is_empty())
        .map(String::as_str)
        .collect();
    let hint = match both.is_empty() {
        true => tr("Open Ciel").to_owned(),
        false => both.join(" — "),
    };
    let has = now.track.is_some();
    // The song's cover, not Ciel's logo: the app already has its own icon on the taskbar.
    let art = use_art()().map(|address| sized(&address, 64));
    let queue = use_context::<Heard>().queue.read().clone();
    let has_next = queue.1 + 1 < queue.0.len() || now.repeat == Repeat::All;
    let label = if now.playing { tr("Pause") } else { tr("Play") };
    let glyph = if now.playing {
        "M7 5h4v14H7zM14 5h4v14h-4z"
    } else {
        "M8 5v14l11-7z"
    };
    let [back, playing, ahead] = [(); 3].map(|()| runtime.clone());
    let (opening, naming) = (main.clone(), main.clone());
    rsx! {
        div { class: "widget", role: "region", "aria-label": tr("Ciel taskbar player"),
            oncontextmenu: move |event: MouseEvent| {
                event.prevent_default();
                let (main, runtime) = (main.clone(), runtime.clone());
                let owner = window().window.hwnd();
                // This waits for a reply, which the button press must not.
                spawn(async move {
                    match screen::ask(owner, &[tr("Open Ciel"), tr("Hide taskbar player")]) {
                        Some(0) => open(&main),
                        Some(1) => {
                            runtime.online().keep_desktop_switch(TASKBAR, false);
                            on.set(false);
                        }
                        _ => {}
                    }
                });
            },
            button { class: "cover", title: tr("Open Ciel"), "aria-label": tr("Open Ciel"), onclick: move |_| open(&opening),
                match art {
                    Some(src) => rsx! { img { src: "{src}", alt: "", referrerpolicy: "no-referrer" } },
                    None => rsx! { svg { view_box: "0 0 24 24", path { d: NOTE } } },
                }
            }
            button { class: "track", title: "{hint}", onclick: move |_| open(&naming),
                span { class: "title", if title.is_empty() { {tr("Nothing playing")} } else { "{title}" } }
                span { class: "artist", if artist.is_empty() { "Ciel" } else { "{artist}" } }
            }
            button { class: "transport", "aria-label": tr("Previous"), title: tr("Previous"), disabled: !has,
                onclick: move |_| back.back(),
                svg { view_box: "0 0 24 24", path { d: "M5 5h3v14H5zM19 5v14L9 12z" } }
            }
            button { class: "transport play", "aria-label": label, title: label, disabled: !has,
                onclick: move |_| playing.player().play_pause(),
                svg { view_box: "0 0 24 24", path { d: glyph } }
            }
            button { class: "transport", "aria-label": tr("Next"), title: tr("Next"), disabled: !has_next,
                onclick: move |_| ahead.next(),
                svg { view_box: "0 0 24 24", path { d: "M16 5h3v14h-3zM5 5v14l10-7z" } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use ciel_platform::shell::screen::Area;

    use super::*;

    #[test]
    fn sits_in_a_bottom_taskbar_and_nowhere_else() {
        let area = |y, height| Area {
            x: 0,
            y,
            width: 1920,
            height,
        };
        let on = |free| Screen {
            all: area(0, 1080),
            free,
            scale: 1.0,
        };
        let usual = on(area(0, 1032));
        assert_eq!(spot(&usual, true), Some((4, 1038, 36.0)));
        assert_eq!(spot(&usual, false), Some((1418, 1038, 36.0)));
        let thin = on(area(0, 1050));
        assert_eq!(spot(&thin, true), Some((4, 1052, 26.0)));
        // The taskbar is at the top, hidden or on the side.
        for free in [area(48, 1032), area(0, 1080)] {
            assert_eq!(spot(&on(free), true), None);
        }
    }
}
