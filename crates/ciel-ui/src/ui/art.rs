//! A cover or portrait, loaded at the size shown.

use std::sync::Arc;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use ciel_core::pictures::sized;
use dioxus::prelude::*;

use crate::{icons::Icon, state::use_runtime};

#[component]
pub fn Art(
    src: Option<String>,
    /// Display width, so no larger image is downloaded.
    width: u32,
    #[props(default = 1.0)] aspect: f64,
    #[props(default = "var(--radius-artwork-medium)")] radius: &'static str,
    #[props(default, into)] class: String,
    /// The symbol in the frame when there is no picture.
    #[props(default)]
    missing: &'static str,
) -> Element {
    // The URL that has loaded, so a new one fades in again.
    let mut arrived = use_signal(String::new);
    // Twice the size for high-density screens. Wide pictures are left as they are.
    let address = src
        .filter(|a| a.starts_with("https://") || a.starts_with("data:"))
        .map(|a| match a.starts_with("data:") || aspect != 1.0 {
            true => a,
            false => sized(&a, width * 2),
        });
    rsx! {
        div {
            class: "relative isolate w-full overflow-hidden bg-joe artwork-stroke [contain:layout_style_paint] {class}",
            style: "aspect-ratio: {aspect}; border-radius: {radius}",
            if let Some(address) = address {
                img {
                    key: "{address}",
                    class: "absolute inset-0 size-full object-cover opacity-0 transition-opacity duration-250 ease-in-out data-loaded:opacity-100",
                    "data-loaded": (*arrived.read() == address).then_some("true"),
                    src: "{address}",
                    alt: "",
                    loading: "lazy",
                    decoding: "async",
                    draggable: "false",
                    referrerpolicy: "no-referrer",
                    onload: move |_| arrived.set(address.clone()),
                }
            } else if !missing.is_empty() {
                span { class: "absolute inset-0 grid place-items-center text-secondary",
                    Icon { name: missing, size: width.min(48) / 2 + 6 }
                }
            }
        }
    }
}

/// A picture the window can show: an address as it is, or a file's own cover.
pub fn picture(thumbnail: Option<&str>, cover: Option<Arc<[u8]>>) -> Option<String> {
    match (thumbnail, cover) {
        (Some(address), _) if address.starts_with("https://") => Some(address.to_owned()),
        (_, Some(bytes)) => {
            let kind = if bytes.starts_with(b"\x89PNG") {
                "png"
            } else {
                "jpeg"
            };
            Some(format!(
                "data:image/{kind};base64,{}",
                STANDARD.encode(bytes)
            ))
        }
        _ => None,
    }
}

/// A song's cover in a list: the web one, or else the one inside its file.
#[component]
pub fn TrackArt(
    id: String,
    thumbnail: Option<String>,
    width: u32,
    #[props(default = "var(--radius-artwork-small)")] radius: &'static str,
) -> Element {
    let runtime = use_runtime();
    let online = thumbnail
        .as_deref()
        .is_some_and(|a| a.starts_with("https://"));
    let inside = use_resource(use_reactive!(|(id, online)| {
        let runtime = runtime.clone();
        async move {
            if online {
                return None;
            }
            let read = tokio::task::spawn_blocking(move || picture(None, runtime.cover(&id)));
            read.await.ok()?
        }
    }));
    let src = match online {
        true => thumbnail,
        false => inside().flatten(),
    };
    rsx! { Art { src, width, radius } }
}
