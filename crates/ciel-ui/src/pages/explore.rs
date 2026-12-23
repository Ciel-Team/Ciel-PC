//! Explore, arranged as the phone's: the add-ons' genre rows, new releases with the
//! first few large, then moods and genres.

use ciel_core::{
    choices::feed_countries,
    model::{Item, Layout, Shelf},
};
use ciel_runtime::feeds;
use dioxus::prelude::*;

use crate::{
    actions,
    load::{Load, use_page},
    nav::use_nav,
    pages::Header,
    state::use_runtime,
    ui::{
        art::Art,
        explore::MoodRow,
        shelf::{SECTION, ShelfArrows, ShelfRow},
        states::{Failed, Loading},
    },
};

/// How many of the first shelf are shown large.
const HEROES: usize = 6;

#[component]
pub fn Explore() -> Element {
    let runtime = use_runtime();
    let (feed, again) = use_page("new releases".into(), |online| {
        Ok(online.youtube()?.new_releases(&feed_countries())?.shelves)
    });
    let (groups, _) = use_page("categories".into(), |online| online.youtube()?.categories());
    let (charts, _) = use_page("charts".into(), feeds::charts);
    let replay = runtime.replay().clone();
    let (own, _) = use_page("personal".into(), move |online| {
        feeds::personal(online, &replay)
    });
    let key = use_hook(|| {
        let addons = runtime.online().addons();
        let ids = addons.iter().filter(|a| a.enabled).map(|a| a.id.as_str());
        format!("addons explore {}", ids.collect::<Vec<_>>().join(" "))
    });
    let replay = runtime.replay().clone();
    let (addons, _) = use_page(key, move |online| {
        anyhow::Ok(feeds::addon_explore(online, &replay))
    });
    // The albums chart leads; radios Home has no room for follow.
    let releases = match feed {
        Load::Waiting => rsx! { Loading {} },
        Load::Failed(why) => rsx! { Failed { why: why.to_string(), again } },
        Load::Ready(new) => {
            let mut shelves = Vec::new();
            if let Load::Ready(charts) = &charts {
                let albums = charts.iter().filter(|s| s.layout == Layout::Square);
                shelves.extend(albums.cloned());
            }
            shelves.extend(new.iter().cloned());
            if let Load::Ready(own) = &own {
                shelves.extend(own.explore.iter().cloned());
            }
            rsx! { Releases { shelves } }
        }
    };
    rsx! {
        Header { title: "Explore" }
        if let Load::Ready(rows) = addons {
            for (place, shelf) in rows.iter().cloned().enumerate() {
                ShelfRow { key: "{place}-{shelf.title}", shelf }
            }
        }
        {releases}
        if let Load::Ready(groups) = groups {
            MoodRow { groups: groups.to_vec() }
        }
    }
}

/// Six large cards first, then the rest of that shelf and the other shelves.
#[component]
fn Releases(shelves: Vec<Shelf>) -> Element {
    let mut shown = shelves.into_iter().filter(|shelf| !shelf.items.is_empty());
    let Some(mut first) = shown.next() else {
        return rsx! {};
    };
    let heroes: Vec<Item> = first.items.drain(..first.items.len().min(HEROES)).collect();
    rsx! {
        section { class: SECTION, "aria-label": "New releases",
            div { class: "group/shelf relative mb-2", "data-shelf-row": "true",
                ul { class: "explore-heroes",
                    for (place, item) in heroes.into_iter().enumerate() {
                        Hero { key: "{item.id}-{place}", item }
                    }
                }
                ShelfArrows {}
            }
        }
        if !first.items.is_empty() {
            ShelfRow { shelf: first }
        }
        for (place, shelf) in shown.enumerate() {
            ShelfRow { key: "{place}-{shelf.title}", shelf }
        }
    }
}

/// A large card: what it is, its name and whose it is, over a wide cover.
#[component]
fn Hero(item: Item) -> Element {
    let runtime = use_runtime();
    let nav = use_nav();
    let (kind, by) = item
        .subtitle
        .split_once(" • ")
        .unwrap_or(("", &item.subtitle));
    let (kind, by) = (kind.to_uppercase(), by.to_owned());
    let opened = item.clone();
    rsx! {
        li {
            button { onclick: move |_| actions::open(&runtime, nav, &opened),
                span { class: "explore-kind", "{kind}" }
                span { "{item.title}" }
                span { class: "text-secondary", "{by}" }
                Art { src: item.thumbnail.clone(), width: 360, aspect: 1.5, radius: "10px" }
            }
        }
    }
}
