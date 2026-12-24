//! The top edge: window drag area, close handle and video quality.

use ciel_core::youtube::Picture;
use dioxus::prelude::*;

use super::layout::Layout;
use crate::i18n::tr;
use crate::{panel::Panels, player::video::QualitySwitcher, ui::menu::leave_full_screen};

#[component]
pub(super) fn Top(
    layout: Layout,
    /// The song's music video, when it has one.
    picture: Option<Picture>,
) -> Element {
    let mut panels = use_context::<Panels>();
    let hidden = layout.hidden();
    // Closing the player also leaves full screen.
    use_drop(leave_full_screen);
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
        if let Some(picture) = picture.filter(|_| layout.video) {
            div { class: "absolute top-[18px] z-3 transition-[opacity,right] duration-300 ease-panel {layout.right()}{hidden}",
                QualitySwitcher { heights: picture.heights }
            }
        }
    }
}
