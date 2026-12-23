//! The blurred cover behind everything.

use ciel_core::pictures::sized;
use dioxus::prelude::*;

/// The cover, shown over a small placeholder until loaded, with a glow underneath.
#[component]
pub fn Cover(address: String) -> Element {
    let mut arrived = use_signal(|| false);
    let layer = "absolute inset-0 size-full rounded-[inherit] object-cover opacity-0 transition-opacity duration-300 ease-in-out";
    let (small, glow, large) = (
        sized(&address, 60),
        sized(&address, 120),
        sized(&address, 1200),
    );
    rsx! {
        img { class: "{layer} -z-1 translate-y-2 scale-96 blur-[20px] saturate-200 data-loaded:opacity-40",
            "data-loaded": arrived().then_some("true"),
            src: "{glow}", alt: "", referrerpolicy: "no-referrer", decoding: "async",
        }
        img { class: "absolute inset-0 size-full rounded-[inherit] object-cover", src: "{small}", alt: "", referrerpolicy: "no-referrer" }
        img { class: "{layer} data-loaded:opacity-100",
            "data-loaded": arrived().then_some("true"),
            src: "{large}", alt: "", referrerpolicy: "no-referrer", decoding: "async",
            onload: move |_| arrived.set(true),
        }
    }
}

/// Blurred background cover; tries the next address if one fails.
#[component]
pub fn Backdrop(sources: Vec<String>) -> Element {
    let mut at = use_signal(|| 0);
    let mut loaded = use_signal(|| false);
    let Some(source) = sources.get(at()).cloned() else {
        return rsx! {};
    };
    rsx! {
        div { class: "ciel-artwork-backdrop", "data-loaded": loaded().then_some("true"), "aria-hidden": "true",
            img { key: "{source}", src: "{source}", alt: "", referrerpolicy: "no-referrer", decoding: "async",
                onload: move |_| loaded.set(true),
                onerror: move |_| {
                    loaded.set(false);
                    at += 1;
                },
            }
        }
    }
}
