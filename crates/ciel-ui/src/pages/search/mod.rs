//! Search page: the box, where to search, then categories or results.

mod field;
mod suggestions;

use ciel_core::{
    model::{Item, Kind, Layout, SearchResults, Shelf},
    player::{Source, SourceKind},
};
use dioxus::prelude::*;

use crate::{
    actions,
    load::{Load, use_page},
    nav::use_nav,
    state::{Heard, SearchText, use_runtime},
    ui::{
        art::Art,
        cards::PlayingIndicator,
        menu::use_menu,
        search_bar::ScrollSearchBar,
        shelf::ShelfRow,
        states::{Empty, Failed, Loading},
        tiles::CategoryTiles,
        tracks::TrackList,
    },
};

use crate::i18n::{fill, tr};
use crate::icons::Icon;
use field::{SearchField, kind_label};

const SCOPE: &str = "rounded-[7px] px-3 py-[3px] type-callout-emphasized text-secondary aria-pressed:bg-segmented-selected aria-pressed:text-primary aria-pressed:shadow-[0_1px_3px_rgb(0_0_0/0.12)]";
const TOP: &str = "grid min-h-[118px] w-full cursor-pointer grid-cols-[90px_minmax(0,1fr)] items-center gap-x-3.5 px-3 py-3.5 text-left";
const TOP_MENU: &str = "ciel-search-top-menu absolute right-2 bottom-2 z-3 grid size-7 place-items-center rounded-full text-key opacity-0 transition-opacity duration-100 ease-in-out group-hover/top:opacity-100 focus-visible:opacity-100 hover:bg-quinary";

/// Where a search looks.
// shortcut: version 2 also searched JioSaavn; this app does not have it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Scope {
    Music,
    YouTube,
    Addons,
}

#[component]
pub fn Search() -> Element {
    let SearchText {
        mut typed,
        mut asked,
    } = use_context();
    let ask = use_callback(move |query: String| {
        typed.set(query.clone());
        asked.set(query.trim().to_owned());
    });
    let mut scope = use_signal(|| Scope::Music);
    let has_addons = use_hook({
        let runtime = use_runtime();
        move || runtime.online().addons().iter().any(|addon| addon.enabled)
    });
    let query = asked();
    let at = scope();
    rsx! {
        ScrollSearchBar {
            SearchField { ask, suggests: at == Scope::Music }
        }
        div { class: "mx-(--body-gutter) mt-1 flex",
            div { class: "inline-flex gap-0.5 rounded-[9px] bg-segmented p-0.5", role: "group", "aria-label": tr("Search in"),
                for (one, label) in [(Scope::Music, tr("YouTube Music")), (Scope::YouTube, tr("YouTube")), (Scope::Addons, tr("Addons"))] {
                    if one != Scope::Addons || has_addons {
                        button {
                            key: "{label}",
                            class: SCOPE,
                            "aria-pressed": "{at == one}",
                            onclick: move |_| scope.set(one),
                            "{label}"
                        }
                    }
                }
            }
        }
        if query.is_empty() {
            match at {
                Scope::Music => rsx! { Landing {} },
                Scope::YouTube => rsx! { Empty { title: tr("Search YouTube"), detail: tr("Find a track to play.") } },
                Scope::Addons => rsx! {
                    Empty { title: tr("Search Your Addons"), detail: tr("Songs straight from your addons, in the quality they offer.") }
                },
            }
        } else {
            for (q, at) in [(query, at)] {
                if at == Scope::Music {
                    Results { key: "{q}", query: q }
                } else {
                    Flat { key: "{q} {at:?}", query: q, scope: at }
                }
            }
        }
    }
}

/// Videos from all of YouTube, or songs from the add-ons, as one list.
#[component]
fn Flat(query: String, scope: Scope) -> Element {
    let key = format!("search {scope:?} {query}");
    let asked = query.clone();
    let (found, again) = use_page(key, move |online| match scope {
        Scope::Addons => online.search_addons(&asked),
        _ => online.youtube()?.search_site(&asked),
    });
    match found {
        Load::Waiting => rsx! { Loading {} },
        Load::Failed(why) => rsx! { Failed { why: why.to_string(), again } },
        Load::Ready(tracks) if tracks.is_empty() => rsx! {
            Empty { title: tr("No Results"), detail: fill("Try another search for “{query}”.", &[("query", &query)]) }
        },
        Load::Ready(tracks) => rsx! {
            div { class: "mt-3",
                TrackList {
                    tracks: tracks.to_vec(),
                    source: Source { title: query, kind: SourceKind::Search, id: None },
                }
            }
        },
    }
}

/// Moods and genres, before anything is typed.
#[component]
fn Landing() -> Element {
    let (groups, again) = use_page("categories".into(), |online| online.youtube()?.categories());
    match groups {
        Load::Waiting => rsx! { Loading {} },
        Load::Failed(why) => rsx! { Failed { why: why.to_string(), again } },
        Load::Ready(groups) => rsx! { CategoryTiles { groups: groups.to_vec() } },
    }
}

#[component]
fn Results(query: String) -> Element {
    let key = format!("search {query}");
    let asked = query.clone();
    let (found, again) = use_page(key, move |online| online.youtube()?.search(&asked));
    match found {
        Load::Waiting => rsx! { Loading {} },
        Load::Failed(why) => rsx! { Failed { why: why.to_string(), again } },
        Load::Ready(found) => {
            let shelves = shelves(&found);
            let top = found.top.clone();
            rsx! {
                if top.is_empty() && shelves.is_empty() {
                    Empty { title: tr("No Results"), detail: fill("Try a new search for something other than “{query}”.", &[("query", &query)]) }
                }
                if !top.is_empty() {
                    section { "aria-label": tr("Top Results"),
                        h2 { class: "mx-(--body-gutter) mt-3 type-title-2-emphasized", {tr("Top Results")} }
                        div { class: "mx-(--body-gutter) mt-3 mb-8 grid grid-cols-3 gap-5 max-lg:grid-cols-2 max-[607px]:grid-cols-[minmax(0,1fr)] max-[607px]:gap-1",
                            for item in top {
                                TopResult { key: "{item.id}", item }
                            }
                        }
                    }
                }
                for shelf in shelves {
                    ShelfRow { key: "{shelf.title}", shelf }
                }
            }
        }
    }
}

/// A best match: a card with its cover, and the song menu in its corner.
#[component]
fn TopResult(item: Item) -> Element {
    let runtime = use_runtime();
    let nav = use_nav();
    let menu = use_menu();
    let heard = use_context::<Heard>();
    let (current, playing) = {
        let now = heard.now.read();
        let current = now.track.as_ref().is_some_and(|t| t.video_id == item.id);
        (current, current && (now.playing || now.loading))
    };
    let artists: Vec<&str> = item.artists.iter().map(|a| a.name.as_str()).collect();
    let second = match item.kind == Kind::Artist || artists.is_empty() {
        true => kind_label(item.kind).to_owned(),
        false => format!("{} · {}", kind_label(item.kind), artists.join(", ")),
    };
    let radius = match item.kind {
        Kind::Artist => "50%",
        _ => "var(--radius-artwork-small)",
    };
    let track = item.track();
    let pad = if track.is_some() { "pr-9" } else { "" };
    let opened = item.clone();
    rsx! {
        div { class: "group/top relative rounded-[8px] bg-quinary hover:bg-quaternary",
            button { class: TOP, onclick: move |_| actions::open(&runtime, nav, &opened),
                div { class: "relative w-[90px]",
                    Art { src: item.thumbnail.clone(), width: 90, radius }
                    if current {
                        PlayingIndicator { playing, class: "pointer-events-none absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2" }
                    }
                }
                div { class: "flex min-w-0 flex-col gap-0.5 {pad}",
                    span { class: "line-clamp-2 type-title-3", "{item.title}" }
                    span { class: "truncate type-callout text-secondary", "{second}" }
                }
            }
            if let Some(track) = track {
                button {
                    class: TOP_MENU,
                    "aria-label": fill("More options for {title}", &[("title", &item.title)]),
                    "aria-haspopup": "menu",
                    onclick: move |event| menu.show(track.clone(), &event),
                    Icon { name: "Ellipsis", size: 16 }
                }
            }
        }
    }
}

/// Rows under the best matches, in Apple's order, skipping empty ones.
fn shelves(found: &SearchResults) -> Vec<Shelf> {
    let row = |title: &str, layout, items: &Vec<Item>| {
        (!items.is_empty()).then(|| Shelf {
            title: title.to_owned(),
            strapline: None,
            layout,
            items: items.clone(),
            see_all: None,
        })
    };
    [
        row(tr("Artists"), Layout::Circle, &found.artists),
        row(tr("Albums"), Layout::Square, &found.albums),
        row(tr("Songs"), Layout::Tracks, &found.songs),
        row(tr("Playlists"), Layout::Square, &found.playlists),
        row(tr("Videos"), Layout::Video, &found.videos),
    ]
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_found_gets_a_row() {
        let found = SearchResults {
            songs: vec![Item::default()],
            ..SearchResults::default()
        };
        let rows = shelves(&found);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "Songs");
        assert!(shelves(&SearchResults::default()).is_empty());
    }
}
