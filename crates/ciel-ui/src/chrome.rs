//! The frameless window's buttons, drag strip and resize edges. macOS keeps its traffic
//! lights and needs only the strip.

use dioxus::{
    desktop::{
        tao::{
            event::{Event, WindowEvent},
            window::ResizeDirection,
        },
        use_wry_event_handler, window,
    },
    prelude::*,
};

use crate::i18n::tr;
use crate::icons::Icon;
use crate::{state::use_runtime, tray};

const MAC: bool = cfg!(target_os = "macos");

const EDGES: [(&str, ResizeDirection); 8] = [
    ("north", ResizeDirection::North),
    ("south", ResizeDirection::South),
    ("east", ResizeDirection::East),
    ("west", ResizeDirection::West),
    ("north east", ResizeDirection::NorthEast),
    ("north west", ResizeDirection::NorthWest),
    ("south east", ResizeDirection::SouthEast),
    ("south west", ResizeDirection::SouthWest),
];

const BUTTON: &str = "inline-grid size-11 place-items-center text-secondary transition-colors duration-150 hover:text-primary hover:bg-quinary";
const CLOSE: &str = "inline-grid size-11 place-items-center text-secondary transition-colors duration-150 hover:bg-red hover:text-white";

#[component]
pub fn Chrome() -> Element {
    rsx! {
        div {
            class: "fixed inset-x-0 top-0 z-(--z-web-chrome) h-8",
            onmousedown: move |_| {
                let _ = window().window.drag_window();
            },
            ondoubleclick: move |_| window().toggle_maximized(),
        }
        if !MAC {
            WindowButtons {}
            for (edge, direction) in EDGES {
                div {
                    key: "{edge}",
                    class: "edge {edge}",
                    onmousedown: move |_| {
                        let _ = window().window.drag_resize_window(direction);
                    },
                }
            }
        }
    }
}

/// Minimise, maximise and close.
#[component]
fn WindowButtons() -> Element {
    let closing = use_runtime();
    let mut maximized = use_signal(|| window().window.is_maximized());
    let desktop = window();
    use_wry_event_handler(move |event, _| {
        if let Event::WindowEvent {
            event: WindowEvent::Resized(_),
            ..
        } = event
        {
            let now = desktop.window.is_maximized();
            if *maximized.peek() != now {
                maximized.set(now);
            }
        }
    });
    rsx! {
        div { class: "fixed top-0 right-0 z-(--z-web-chrome) flex",
            button {
                class: BUTTON,
                "aria-label": tr("Minimize"),
                onclick: move |_| window().set_minimized(true),
                Icon { name: "Minus", size: 16 }
            }
            button {
                class: BUTTON,
                "aria-label": if maximized() { tr("Restore") } else { tr("Maximize") },
                onclick: move |_| window().toggle_maximized(),
                if maximized() {
                    Icon { name: "DocumentOnDocument", size: 14 }
                } else {
                    Icon { name: "Square", size: 13 }
                }
            }
            button {
                class: CLOSE,
                "aria-label": tr("Close"),
                onclick: move |_| tray::close_window(closing.online()),
                Icon { name: "Xmark", size: 16 }
            }
        }
    }
}
