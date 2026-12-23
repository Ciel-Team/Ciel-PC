//! Names under the cover, and Stats for Nerds.

use ciel_core::model::Track;
use ciel_runtime::player::read_exclusive;
use dioxus::prelude::*;
use serde_json::Value;

use crate::i18n::{fill, tr};
use crate::{
    nav::{Route, use_nav},
    state::{Heard, use_runtime},
    ui::controls::{AiBadge, ExplicitBadge},
};

const LINK: &str = "cursor-pointer text-start hover:underline focus-visible:underline";

/// The title, the artists and the album, each a link to its page.
#[component]
pub(super) fn Names(track: Track) -> Element {
    let nav = use_nav();
    let problem = use_context::<Heard>().now.read().problem.clone();
    let album = track.album.clone();
    let album_id = album.as_ref().and_then(|album| album.id.clone());
    let album_name = album.map(|album| album.name).unwrap_or_default();
    let title_id = album_id.clone();
    rsx! {
        div { class: "flex min-w-0 flex-1 flex-col gap-0.5",
            div { class: "flex min-w-0 items-center",
                if let Some(id) = title_id {
                    a { class: "ciel-player-title min-w-0 max-w-full self-start truncate {LINK}", tabindex: "0",
                        onclick: move |_| nav.go(Route::Album(id.clone())),
                        "{track.title}"
                    }
                } else {
                    span { class: "ciel-player-title min-w-0 max-w-full self-start truncate", "{track.title}" }
                }
                if track.explicit {
                    ExplicitBadge { size: 14 }
                }
                AiBadge { id: track.video_id.clone(), title: track.title.clone(), names: track.artist_line() }
            }
            span { class: "truncate type-title-3 text-secondary",
                for (at, artist) in track.artists.iter().cloned().enumerate() {
                    if at > 0 {
                        ", "
                    }
                    if let Some(id) = artist.id {
                        a { key: "{at}", class: LINK, tabindex: "0",
                            onclick: move |_| nav.go(Route::Artist(id.clone())),
                            "{artist.name}"
                        }
                    } else {
                        "{artist.name}"
                    }
                }
                if !track.artists.is_empty() && !album_name.is_empty() {
                    span { "aria-hidden": "true", class: "mx-1 inline-block align-[-0.06em] text-[1.45em] font-semibold leading-none", "·" }
                }
                if let Some(id) = album_id {
                    a { class: LINK, tabindex: "0",
                        onclick: move |_| nav.go(Route::Album(id.clone())),
                        "{album_name}"
                    }
                } else {
                    "{album_name}"
                }
            }
            if let Some(problem) = problem {
                span { class: "truncate type-callout-medium text-key", role: "alert", "{problem}" }
            }
            NerdStats {}
        }
    }
}

/// Stream details, when turned on in settings.
#[component]
fn NerdStats() -> Element {
    let runtime = use_runtime();
    let now = use_context::<Heard>().now.read().clone();
    let on = use_hook(|| {
        let store = runtime.online().store();
        store.settings.get("showNerdStats").and_then(Value::as_bool) == Some(true)
    });
    if !on || now.track.is_none() {
        return rsx! {};
    }
    let stream = match now.stream.as_str() {
        "" => tr("Measuring the stream…"),
        stream => stream,
    };
    let upgrading = now
        .track
        .as_ref()
        .is_some_and(|track| runtime.online().upgrading(&track.video_id));
    let looking = match upgrading {
        false => "",
        true if read_exclusive(&runtime.online().store()) => tr(" · Upgrading To Bit-Perfect…"),
        true => tr(" · Upgrading quality…"),
    };
    let automix = now.automix.then(|| match &now.mix_style {
        Some(style) if now.mixing => fill("Automix · mixing now · {style}", &[("style", &style)]),
        Some(style) => fill("Automix · {style} mix ready", &[("style", &style)]),
        None => tr("Automix · waiting").to_owned(),
    });
    rsx! {
        div { class: "mt-1 flex min-w-0 flex-col gap-px type-[500_11px/14px] tabular-nums [text-shadow:0_1px_4px_rgb(0_0_0/0.55)]",
            span { class: "truncate text-secondary", "{stream}{looking}" }
            if let Some(automix) = automix {
                span { class: "truncate text-tertiary", "{automix}" }
            }
        }
    }
}
