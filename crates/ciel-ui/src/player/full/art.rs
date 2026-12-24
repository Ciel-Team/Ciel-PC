//! The blurred cover behind everything.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use ciel_core::pictures::sized;
use ciel_runtime::sharpen;
use dioxus::prelude::*;

use crate::look::Looks;

/// A tiny cover from inside a song's file, made larger. Web covers come large already.
fn upscaled(address: &str) -> Option<String> {
    let file = STANDARD
        .decode(address.strip_prefix("data:")?.split_once(',')?.1)
        .ok()?;
    let png = sharpen::cover(&file, 1200)?;
    Some(format!("data:image/png;base64,{}", STANDARD.encode(png)))
}

/// The cover, shown over a small placeholder until loaded, with a glow underneath.
#[component]
pub fn Cover(address: String) -> Element {
    let mut arrived = use_signal(|| false);
    let layer = "absolute inset-0 size-full rounded-[inherit] object-cover opacity-0 transition-opacity duration-300 ease-in-out";
    let (small, glow, plain) = (
        sized(&address, 60),
        sized(&address, 120),
        sized(&address, 1200),
    );
    let crisp = use_context::<Looks>().0.read().sharpen;
    let larger = use_resource(use_reactive!(|(address, crisp)| async move {
        let found = tokio::task::spawn_blocking(move || crisp.then(|| upscaled(&address))?);
        found.await.ok().flatten()
    }));
    let large = larger().flatten().unwrap_or(plain);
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
