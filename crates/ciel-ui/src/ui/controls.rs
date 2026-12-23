//! Small controls used in several places.

use ciel_core::{ai_music, model::Named};
use dioxus::prelude::*;

use crate::i18n::tr;
use crate::{
    nav::{Route, use_nav},
    state::SavedChanged,
};

/// Artist names with commas, each a link where YouTube has a page for it.
#[component]
pub fn ArtistLinks(artists: Vec<Named>) -> Element {
    let nav = use_nav();
    rsx! {
        for (place, artist) in artists.into_iter().enumerate() {
            span { key: "{artist.name}-{place}",
                if place > 0 {
                    ", "
                }
                if let Some(id) = artist.id {
                    a {
                        class: "cursor-pointer hover:underline",
                        tabindex: "0",
                        onclick: move |_| nav.go(Route::Artist(id.clone())),
                        "{artist.name}"
                    }
                } else {
                    "{artist.name}"
                }
            }
        }
    }
}

/// The volume track, with a larger range hit area over it for pointer and keyboard.
#[component]
pub fn LevelSlider(
    min: f64,
    max: f64,
    step: f64,
    value: f64,
    #[props(into)] label: String,
    onchange: EventHandler<f64>,
    #[props(default, into)] class: String,
    #[props(default)] disabled: bool,
    /// Fills out from the middle, for a level that goes both ways.
    #[props(default)]
    centered: bool,
) -> Element {
    let fraction = match max > min {
        true => ((value - min) / (max - min)).clamp(0.0, 1.0),
        false => 0.0,
    };
    let start: f64 = if centered { 0.5 } else { 0.0 };
    let left = start.min(fraction) * 100.0;
    let width = (fraction - start).abs() * 100.0;
    rsx! {
        span {
            class: "group/level relative flex h-8 min-w-0 items-center {class}",
            "data-disabled": disabled.then_some("true"),
            span {
                "aria-hidden": "true",
                class: "relative h-1 w-full overflow-hidden rounded-pill bg-quaternary transition-[height] duration-120 ease-in-out group-hover/level:h-2 group-has-[:active]/level:h-2 group-has-[:focus-visible]/level:outline-2 group-has-[:focus-visible]/level:outline-offset-2 group-has-[:focus-visible]/level:outline-key motion-reduce:transition-none",
                span {
                    class: "absolute inset-y-0 bg-secondary transition-[background-color] duration-120 ease-in-out group-hover/level:bg-primary group-has-[:active]/level:bg-primary motion-reduce:transition-none",
                    style: "left: {left}%; width: {width}%",
                }
                if centered {
                    span { class: "absolute inset-y-0 left-1/2 w-px bg-secondary" }
                }
            }
            input {
                r#type: "range",
                onkeydown: crate::keys::stay,
                min: "{min}",
                max: "{max}",
                step: "{step}",
                value: "{value}",
                "aria-label": "{label}",
                disabled,
                class: "absolute inset-0 size-full cursor-pointer opacity-0 disabled:cursor-not-allowed",
                oninput: move |event| {
                    if let Ok(to) = event.value().parse() {
                        onchange.call(to);
                    }
                },
            }
        }
    }
}

/// Three bars rising in turn, while something loads.
#[component]
pub fn PillLoader(#[props(default = 20)] size: u32) -> Element {
    rsx! {
        span {
            class: "inline-flex flex-none items-center justify-center gap-[18%]",
            style: "width: {size}px; height: {size}px",
            "aria-hidden": "true",
            for bar in 0..3 {
                span {
                    key: "{bar}",
                    class: "h-[78%] w-[18%] rounded-pill bg-current animate-pill-wave motion-reduce:animate-none",
                    style: "animation-delay: {bar * 160}ms",
                }
            }
        }
    }
}

/// The boxed "E", drawn as one shape with the letter cut out of it.
/// "AI" beside a song that is, or sounds, made by AI.
#[component]
pub fn AiBadge(
    id: String,
    #[props(into)] title: String,
    #[props(default, into)] names: String,
) -> Element {
    // Redraws when a song that is playing has just been listened to.
    use_context::<SavedChanged>().0.read();
    if !ai_music::marked(&id, &title, &names) {
        return rsx! {};
    }
    rsx! {
        span {
            class: "ms-1 inline-block shrink-0",
            style: "font: 600 9px/14px var(--font-family); padding: 0 4px; border-radius: 3px; background: #d9a44140; color: #d9a441",
            role: "img",
            "aria-label": "Likely made with AI",
            title: "Likely made with AI",
            "AI"
        }
    }
}

#[component]
pub fn ExplicitBadge(#[props(default = 12)] size: u32) -> Element {
    rsx! {
        svg {
            class: "ms-1 inline-block shrink-0 align-[-1px] text-secondary",
            width: "{size}",
            height: "{size}",
            view_box: "0 0 12 12",
            role: "img",
            "aria-label": tr("Explicit"),
            path {
                fill: "currentColor",
                "fill-rule": "evenodd",
                d: "M2.5 0h7A2.5 2.5 0 0 1 12 2.5v7A2.5 2.5 0 0 1 9.5 12h-7A2.5 2.5 0 0 1 0 9.5v-7A2.5 2.5 0 0 1 2.5 0ZM3.9 3v6h4.2V7.75H5.35v-1.15H7.8V5.4H5.35V4.25H8.1V3Z",
            }
        }
    }
}
