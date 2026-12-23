//! YouTube Music's mixes for you: stations, shelves and cards.

use ciel_core::model::Item;
use ciel_runtime::radio::{self, Mixes, Station};
use dioxus::prelude::*;

use super::{NOTE, StationGrid, use_station};
use crate::i18n::tr;
use crate::{
    load::{Load, use_page},
    ui::{
        art::Art,
        shelf::{SECTION, Scroller, ShelfTitle},
        tint::use_artwork_color,
    },
};

fn mix(item: &Item) -> Station {
    let mut station = Station::mix(item);
    if station.artist.is_empty() {
        station.artist = tr("Ciel mix").into();
    }
    station
}

#[component]
pub(super) fn Yours() -> Element {
    let (mixes, again) = use_page("radio mixes".into(), |online| {
        radio::mixes(&online.youtube()?)
    });
    match mixes {
        Load::Waiting => rsx! {
            div { class: "grid grid-cols-3 gap-3 px-(--body-gutter) pt-9 lg:grid-cols-6", "aria-label": tr("Loading stations"), role: "status",
                for place in 0..6 {
                    div { key: "{place}", class: "aspect-square animate-pulse rounded-[12px] bg-quaternary motion-reduce:animate-none" }
                }
            }
        },
        Load::Failed(_) => rsx! {
            p { class: "mt-4 {NOTE}",
                {tr("Your mixes couldn’t load. ")}
                button { class: "text-key", onclick: move |_| again.call(()), {tr("Retry")} }
            }
        },
        Load::Ready(mixes) => {
            let Mixes {
                stations,
                yours,
                moods,
            } = Mixes::clone(&mixes);
            let stations: Vec<Station> = stations.iter().map(mix).collect();
            rsx! {
                StationGrid { title: tr("Stations"), stations }
                MixShelf { title: tr("Made for you"), items: yours }
                for (title, items) in moods {
                    MixShelf { key: "{title}", title: title, items, compact: true }
                }
            }
        }
    }
}

#[component]
fn MixShelf(title: String, items: Vec<Item>, #[props(default)] compact: bool) -> Element {
    if items.is_empty() {
        return rsx! {};
    }
    let (kind, class) = match compact {
        true => ("square", ""),
        false => ("editorial", "[--xs-width:240px] lg:auto-cols-[240px]!"),
    };
    rsx! {
        section { class: SECTION, "aria-label": "{title}",
            ShelfTitle { title: title.clone(), to: None }
            Scroller { kind, class,
                for item in items {
                    li { key: "{item.id}",
                        MixCard { station: mix(&item), compact }
                    }
                }
            }
        }
    }
}

#[component]
fn MixCard(station: Station, compact: bool) -> Element {
    let (loading, start) = use_station();
    let tint = use_artwork_color(station.artwork.clone().filter(|_| !compact));
    let asked = station.clone();
    if compact {
        return rsx! {
            button {
                r#type: "button",
                disabled: loading(),
                class: "block w-full text-left focus-visible:outline-2 focus-visible:outline-key",
                onclick: move |_| start.call(asked.clone()),
                Art { src: station.artwork.clone(), width: 180, class: "w-full" }
                span { class: "mt-2 block truncate type-callout-emphasized",
                    if loading() { {tr("Starting…")} } else { "{station.title}" }
                }
                span { class: "block truncate type-callout text-secondary", "{station.artist}" }
            }
        };
    }
    let style = tint.map(|tint| {
        let text = if tint.dark { "white" } else { "#151515" };
        format!("background-color: {}; color: {text}", tint.background)
    });
    rsx! {
        button {
            r#type: "button",
            disabled: loading(),
            class: "block w-full overflow-hidden rounded-[14px] bg-quaternary text-left focus-visible:outline-2 focus-visible:outline-key",
            style,
            onclick: move |_| start.call(asked.clone()),
            Art { src: station.artwork.clone(), width: 240, radius: "0", class: "w-full" }
            span { class: "block px-3 py-2.5",
                span { class: "block truncate type-title-3-emphasized",
                    if loading() { {tr("Starting…")} } else { "{station.title}" }
                }
                span { class: "line-clamp-2 min-h-[2.5em] type-callout opacity-75", "{station.artist}" }
            }
        }
    }
}
