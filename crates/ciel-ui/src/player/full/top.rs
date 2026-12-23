//! The top edge: window drag area, close handle and corner buttons.

use ciel_core::youtube::Picture;
use dioxus::desktop::tao::window::Fullscreen;
use dioxus::prelude::*;

use super::layout::Layout;
use crate::i18n::tr;
use crate::{icons::Icon, panel::Panels, player::video::QualitySwitcher};

#[component]
pub(super) fn Top(
    layout: Layout,
    song: String,
    /// The song's music video, when it has one.
    picture: Option<Picture>,
    /// The song whose video was asked for.
    watched: Signal<Option<String>>,
) -> Element {
    let mut panels = use_context::<Panels>();
    let (video, hidden, corner) = (layout.video, layout.hidden(), layout.corner());
    let swap = if video { tr("Photo") } else { tr("Film") };
    rsx! {
        div { class: "absolute inset-x-0 top-0 z-1 h-9", "data-window-drag": "true", onmousedown: move |_| {
            let _ = dioxus::desktop::window().window.drag_window();
        } }
        button {
            class: "group/grabber absolute top-0 left-1/2 z-2 flex h-9 w-28 -translate-x-1/2 touch-none cursor-grab items-start justify-center pt-2.5 transition-opacity duration-300 focus-visible:outline-none active:cursor-grabbing{hidden}",
            "aria-label": tr("Minimize player"),
            "data-fs-grabber": "true",
            title: tr("Slide down or click to minimize"),
            onclick: move |_| panels.full.set(false),
            span { class: "h-1 w-9 rounded-pill bg-white/30 transition-[width,background-color] duration-150 group-hover/grabber:w-11 group-hover/grabber:bg-white/55 group-focus-visible/grabber:bg-white/65" }
        }
        button { class: "{corner} top-4 left-5", "aria-label": tr("Close"),
            onmounted: move |event| async move {
                let _ = event.set_focus(true).await;
            },
            onclick: move |_| panels.full.set(false),
            Icon { name: "ChevronDown", size: 22 }
        }
        if let Some(picture) = picture {
            button { class: "{corner} top-4 left-16",
                "aria-label": if video { tr("Show artwork") } else { tr("Show music video") },
                "aria-pressed": "{video}",
                onclick: move |_| watched.set((!video).then(|| song.clone())),
                Icon { name: swap, size: 18 }
            }
            if video {
                div { class: "absolute top-[18px] z-3 transition-[opacity,right] duration-300 ease-panel {layout.quality_right()}{hidden}",
                    QualitySwitcher { heights: picture.heights }
                }
            }
        }
        WindowFullScreen { class: "{corner} top-4 {layout.right()}" }
    }
}

/// Full-screen toggle, hidden when the window is already maximised.
#[component]
fn WindowFullScreen(class: String) -> Element {
    let window = dioxus::desktop::window();
    let mut filling = use_signal(|| window.window.fullscreen().is_some());
    let mut ours = use_signal(|| false);
    // Closing the player also leaves full screen.
    use_drop(move || {
        if *ours.peek() {
            dioxus::desktop::window().window.set_fullscreen(None);
        }
    });
    if window.window.is_maximized() && !filling() {
        return rsx! {};
    }
    let (label, symbol) = match filling() {
        true => (tr("Exit full screen"), "ArrowDownRightAndArrowUpLeft"),
        false => (tr("Enter full screen"), "ArrowUpLeftAndArrowDownRight"),
    };
    rsx! {
        button { class, "aria-label": label,
            onclick: move |_| {
                let to = !filling();
                window.window.set_fullscreen(to.then_some(Fullscreen::Borderless(None)));
                filling.set(to);
                ours.set(to);
            },
            Icon { name: symbol, size: 18 }
        }
    }
}
