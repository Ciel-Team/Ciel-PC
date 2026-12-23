//! Moods and "See All" pages.

use std::sync::Arc;

use ciel_core::{
    model::{BrowsePage, Item, Kind, Layout, Link},
    moods::ACTIVITIES,
    player::SourceKind,
};
use dioxus::prelude::*;

use crate::i18n::tr;
use crate::{
    actions,
    load::{Load, use_page},
    pages::Header,
    state::{Heard, use_runtime},
    ui::{
        cards::Card,
        form::Select,
        moods::{self, ACTIVITY, MoodTile},
        shelf::ShelfRow,
        states::{Empty, Failed, Loading},
        tracks::TrackList,
    },
};

/// "See All" grids: the shelf's columns, wrapping instead of scrolling.
pub const GRID: &str = "mx-(--body-gutter) mt-5 mb-10 grid grid-cols-[repeat(auto-fill,minmax(170px,1fr))] gap-x-5 gap-y-6 data-wide:grid-cols-[repeat(auto-fill,minmax(240px,1fr))] max-sm:grid-cols-2 max-sm:gap-x-3 max-sm:data-wide:grid-cols-1 min-[1260px]:grid-cols-5 min-[1260px]:data-wide:grid-cols-4 min-[1580px]:grid-cols-6";

/// How an item looks on its own in a grid.
fn layout(item: &Item) -> Layout {
    match item.kind {
        Kind::Artist => Layout::Circle,
        _ if item.wide => Layout::Video,
        _ => Layout::Square,
    }
}

#[component]
pub fn Moods() -> Element {
    let heard = use_context::<Heard>();
    let shown = moods::suggested(heard);
    let activity = ACTIVITY();
    rsx! {
        Header { title: tr("Moods") }
        div { class: "mx-(--body-gutter) mb-4 flex items-center gap-3",
            span { class: "type-body text-secondary", {tr("Current activity")} }
            Select {
                label: tr("Current activity"),
                value: activity,
                options: ACTIVITIES.iter().map(|a| ((*a).to_owned(), (*a).to_owned())).collect::<Vec<_>>(),
                onchange: move |to| *ACTIVITY.write() = to,
            }
        }
        div { class: "live-mood-grid",
            for mood in shown {
                MoodTile { key: "{mood.id}", id: mood.id }
            }
        }
    }
}

#[component]
pub fn Browse(id: String, params: Option<String>, title: String) -> Element {
    let link = Link {
        browse_id: id,
        params,
    };
    let key = format!("browse {} {:?}", link.browse_id, link.params);
    let fetch = use_page(key, move |online| {
        let part = online.youtube()?.browse(&link)?;
        Ok((Arc::new(part.data), part.next))
    });
    listing(title, fetch)
}

/// A fetched page and the token for the rest of it.
type FirstPart = (Arc<BrowsePage>, Option<String>);

/// A page heading above a spinner, error or content.
pub fn listing(title: String, (page, again): (Load<FirstPart>, Callback<()>)) -> Element {
    rsx! {
        match page {
            Load::Waiting => rsx! { Header { title, back: true }, Loading {} },
            Load::Failed(why) => rsx! { Header { title, back: true }, Failed { why: why.to_string(), again } },
            Load::Ready(part) => rsx! {
                Parts { title, first: part.0.clone(), next: part.1.clone() }
            },
        }
    }
}

/// A page loaded in parts: a card grid, song list or shelves.
#[component]
pub fn Parts(
    title: String,
    first: ReadSignal<Arc<BrowsePage>>,
    next: ReadSignal<Option<String>>,
) -> Element {
    let runtime = use_runtime();
    let mut more = use_signal(Vec::<(Arc<BrowsePage>, Option<String>)>::new);
    let mut busy = use_signal(|| false);
    let token = match more.read().last() {
        Some((_, next)) => next.clone(),
        None => next(),
    };
    let waiting = token.clone();
    let load = use_callback(move |token: String| {
        if *busy.peek() {
            return;
        }
        busy.set(true);
        let online = runtime.online().clone();
        spawn(async move {
            let got =
                tokio::task::spawn_blocking(move || online.youtube()?.more_browse(&token)).await;
            match got {
                Ok(Ok(part)) => more.write().push((Arc::new(part.data), part.next)),
                Ok(Err(problem)) => eprintln!("the rest of the page: {problem:#}"),
                Err(problem) => eprintln!("the rest of the page: {problem}"),
            }
            busy.set(false);
        });
    });
    let parts: Vec<Arc<BrowsePage>> = std::iter::once(first())
        .chain(more.read().iter().map(|(page, _)| page.clone()))
        .collect();
    let shelves: Vec<_> = parts.iter().flat_map(|p| p.shelves.clone()).collect();
    let grid: Vec<_> = parts.iter().flat_map(|p| p.grid.clone()).collect();
    let tracks: Vec<_> = parts.iter().flat_map(|p| p.tracks.clone()).collect();
    let nothing = shelves.is_empty() && grid.is_empty() && tracks.is_empty();
    let wide = !grid.is_empty() && grid.iter().all(|item| item.wide);
    let from = actions::source(&title, SourceKind::Library, None);
    rsx! {
        Header { title, back: true }
        if nothing {
            Empty { title: tr("Nothing here yet"), detail: "" }
        }
        if !grid.is_empty() {
            ul { class: GRID, "data-wide": wide.then_some("true"),
                for (place, item) in grid.iter().cloned().enumerate() {
                    li { key: "{place}-{item.id}",
                        Card { layout: layout(&item), item }
                    }
                }
            }
        }
        if !tracks.is_empty() {
            div { class: "pt-7",
                TrackList { tracks, source: from }
            }
        }
        if grid.is_empty() {
            for (place, shelf) in shelves.into_iter().enumerate() {
                ShelfRow { key: "{place}-{shelf.title}", shelf }
            }
        }
        if let Some(token) = token {
            div {
                class: "flex justify-center py-6",
                onvisible: move |_| if let Some(token) = waiting.clone() { load.call(token) },
                button {
                    class: "rounded-pill bg-quinary px-4 py-1.5 type-callout-emphasized",
                    disabled: busy(),
                    onclick: move |_| load.call(token.clone()),
                    if busy() { {tr("Loading…")} } else { {tr("More")} }
                }
            }
        }
    }
}
