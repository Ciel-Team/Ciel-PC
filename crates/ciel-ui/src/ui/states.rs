//! Loading, error and empty states.

use dioxus::prelude::*;

use crate::i18n::tr;
use crate::ui::shelf::{SECTION, Scroller};

pub const STATE: &str =
    "mx-auto my-20 flex max-w-[420px] flex-col items-center gap-2 px-(--body-gutter) text-center";
pub const BUTTON: &str =
    "mt-3 inline-flex h-8 items-center rounded-pill bg-key-bg px-4 type-body-emphasized text-white";
/// A placeholder box with a shimmer.
pub const BLOCK: &str = "relative shrink-0 overflow-hidden rounded-[4px] bg-skeleton [contain:layout_style_paint] after:absolute after:inset-0 after:transform-[translate3d(-100%,0,0)] after:animate-shimmer after:bg-[linear-gradient(90deg,transparent_0,var(--skeleton-shimmer)_50%,transparent_100%)] after:will-change-transform motion-reduce:after:hidden motion-reduce:after:animate-none";

#[component]
pub fn Loading() -> Element {
    rsx! {
        div { role: "status", "aria-label": tr("Loading"), "aria-busy": "true",
            for row in 0..2 {
                section { key: "{row}", class: SECTION, "aria-hidden": "true",
                    div { class: "mx-(--body-gutter) mb-3.5 flex h-[22px] items-center",
                        div { class: "{BLOCK} h-[13px] w-[180px] rounded-[3px]" }
                    }
                    Scroller { kind: "square",
                        for card in 0..6 {
                            li { key: "{card}",
                                div { class: "{BLOCK} aspect-square w-full rounded-artwork-md" }
                                div { class: "{BLOCK} mt-2 h-[11px] w-4/5 rounded-[3px]" }
                                div { class: "{BLOCK} mt-1.5 h-[9px] w-1/2 rounded-[3px]" }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn Failed(why: String, again: Callback<()>) -> Element {
    rsx! {
        div { class: STATE, role: "alert",
            p { class: "type-title-2-emphasized", {tr("Couldn’t load this page")} }
            p { class: "type-body-tall text-secondary", "{why}" }
            button { class: BUTTON, onclick: move |_| again.call(()), {tr("Try Again")} }
        }
    }
}

#[component]
pub fn Empty(title: String, detail: String) -> Element {
    rsx! {
        div { class: STATE,
            p { class: "type-title-2-emphasized", "{title}" }
            if !detail.is_empty() {
                p { class: "type-body-tall text-secondary", "{detail}" }
            }
        }
    }
}
