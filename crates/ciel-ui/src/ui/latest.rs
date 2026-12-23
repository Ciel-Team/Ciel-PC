//! The newest release beside the top songs.

use std::sync::Arc;

use ciel_core::{
    model::{Item, Kind, Shelf, Track},
    player::{Source, SourceKind},
};
use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::{
    actions,
    icons::Icon,
    load::{Load, use_page},
    nav::{Route, use_nav},
    state::use_runtime,
    ui::{
        art::Art,
        cards::TrackCards,
        controls::ExplicitBadge,
        shelf::{ShelfTitle, TrackShelf},
    },
};

/// The year a subtitle names, such as "Single • 2025".
fn year(subtitle: &str) -> Option<u32> {
    let mut words = subtitle.split(|c: char| !c.is_ascii_digit());
    words.find_map(|word| match word.parse() {
        Ok(year @ 1900..2100) if word.len() == 4 => Some(year),
        _ => None,
    })
}

/// The newest album, single or EP on the shelves, else playlist.
pub fn latest_release(shelves: &[Shelf]) -> Option<Item> {
    let of = |kind: Kind| {
        let items = shelves.iter().flat_map(|shelf| shelf.items.iter());
        // Of the same year, the first listed wins.
        let found = items.filter(move |item| item.kind == kind);
        found.reduce(
            |best, item| match year(&item.subtitle) > year(&best.subtitle) {
                true => item,
                false => best,
            },
        )
    };
    of(Kind::Album).or_else(|| of(Kind::Playlist)).cloned()
}

#[component]
pub fn Latest(
    release: Option<Item>,
    tracks: Vec<Track>,
    see_all: Option<Route>,
    source: Source,
) -> Element {
    let Some(release) = release else {
        return rsx! { TrackShelf { title: tr("Top Songs"), to: see_all, tracks, source } };
    };
    rsx! {
        div { class: "relative pt-9",
            div { class: "flex flex-col gap-y-8 md:flex-row md:items-start md:gap-x-7 md:-my-[15px] md:px-(--body-gutter) md:py-[15px] md:scroll-px-(--body-gutter) md:overflow-x-auto md:overflow-y-hidden md:overscroll-x-none md:snap-x md:snap-mandatory md:scroll-smooth md:motion-reduce:scroll-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden",
                div { class: "shrink-0 max-md:px-(--body-gutter) md:snap-start",
                    Release { key: "{release.id}", item: release }
                }
                if !tracks.is_empty() {
                    section { class: "min-w-0 md:flex-none", "aria-label": tr("Top Songs"),
                        ShelfTitle { title: tr("Top Songs"), to: see_all, class: "mb-3.5 flex min-h-[22px] items-center type-title-2-emphasized max-md:mx-(--body-gutter)" }
                        ul { class: "grid grid-flow-col grid-rows-[repeat(4,max-content)] auto-cols-[270px] gap-x-2.5 gap-y-0 *:min-w-0 *:snap-start max-md:-my-[15px] max-md:px-(--body-gutter) max-md:py-[15px] max-md:scroll-px-(--body-gutter) max-md:overflow-x-auto max-md:overflow-y-hidden max-md:overscroll-x-none max-md:snap-x max-md:snap-mandatory max-md:scroll-smooth max-md:[scrollbar-width:none] max-md:[&::-webkit-scrollbar]:hidden md:auto-cols-[295px] lg:auto-cols-[310px] lg:gap-x-5 xl:auto-cols-[330px]",
                            TrackCards { tracks, source }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn Release(item: Item) -> Element {
    let runtime = use_runtime();
    let nav = use_nav();
    let id = item.id.clone();
    let album = item.kind == Kind::Album;
    let (page, _) = use_page(format!("release {id}"), move |online| {
        let youtube = online.youtube()?;
        match album {
            true => Ok(Arc::new(youtube.album(&id)?)),
            false => Ok(Arc::new(youtube.playlist(&id)?.data)),
        }
    });
    // "6 songs • 20 minutes" says how many.
    let (songs, tracks) = match &page {
        Load::Ready(page) => {
            let mut parts = page.meta.split('•').map(str::trim);
            let counted = parts.find(|part| part.contains("song"));
            let songs = counted.map_or_else(
                || fill("{count} songs", &[("count", &page.tracks.len())]),
                str::to_owned,
            );
            (Some(songs), page.tracks.clone())
        }
        _ => (None, Vec::new()),
    };
    let kind = match album {
        true => SourceKind::Album,
        false => SourceKind::Playlist,
    };
    let from = actions::source(&item.title, kind, Some(&item.id));
    let play = use_callback(move |()| {
        if !tracks.is_empty() {
            runtime.play_list(tracks.clone(), 0, from.clone());
        }
    });
    let route = actions::page_of(&item);
    let open = use_callback(move |()| match route.clone() {
        Some(route) => nav.go(route),
        None => play.call(()),
    });
    rsx! {
        section { class: "min-w-0 w-fit max-w-full", "aria-label": tr("Latest Release"),
            div { class: "mb-3.5 flex min-h-[22px] items-center",
                h2 { class: "type-title-2-emphasized", {tr("Latest Release")} }
            }
            div { class: "inline-flex max-w-full items-center gap-4",
                div { class: "group/art relative aspect-square size-[180px] sm:size-[196px] shrink-0 overflow-hidden rounded-artwork-lg shadow-[0_8px_24px_-6px_#00000066]",
                    Art { src: item.thumbnail.clone(), width: 200, radius: "var(--radius-artwork-large)", class: "w-full" }
                    a {
                        class: "absolute inset-0 z-1 cursor-pointer rounded-[inherit]",
                        tabindex: "0",
                        "aria-label": "{item.title}",
                        onclick: move |_| open.call(()),
                    }
                    div { class: "pointer-events-none absolute inset-0 z-2 rounded-[inherit] bg-lockup-hover opacity-0 transition-opacity duration-100 ease-in-out group-hover/art:opacity-100 [@media(hover:none)]:opacity-100" }
                    button {
                        r#type: "button",
                        class: "pointer-events-auto absolute bottom-2.5 left-2.5 z-3 grid size-8 place-items-center rounded-full bg-[#00000066] text-white opacity-0 shadow-[0_2px_8px_#0000004d] ring-1 ring-white/15 [backdrop-filter:saturate(180%)_blur(16px)] transition-[opacity,transform,background-color] duration-150 group-hover/art:opacity-100 [@media(hover:none)]:opacity-100 focus-visible:opacity-100 hover:scale-105 hover:bg-(--artist-icon,var(--keyColorBG)) active:scale-95 disabled:opacity-45",
                        "aria-label": fill("Play {title}", &[("title", &item.title)]),
                        onclick: move |event| {
                            event.stop_propagation();
                            play.call(());
                        },
                        Icon { name: "PlayFill", size: 15 }
                    }
                }
                a {
                    class: "group/title flex min-w-0 max-w-[168px] cursor-pointer flex-col gap-0.5",
                    tabindex: "0",
                    onclick: move |_| open.call(()),
                    if !item.subtitle.is_empty() {
                        span { class: "truncate type-callout text-secondary", "{item.subtitle}" }
                    }
                    span { class: "flex min-w-0 items-baseline type-body-emphasized text-primary group-hover/title:underline",
                        span { class: "min-w-0 line-clamp-2 break-words", "{item.title}" }
                        if item.explicit {
                            ExplicitBadge {}
                        }
                    }
                    if let Some(songs) = songs {
                        span { class: "truncate type-callout text-secondary", "{songs}" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ciel_core::model::Layout;

    #[test]
    fn the_newest_album_is_the_latest_release() {
        let item = |kind, subtitle: &str| Item {
            kind,
            subtitle: subtitle.to_owned(),
            ..Item::default()
        };
        let shelf = Shelf {
            title: String::new(),
            strapline: None,
            see_all: None,
            layout: Layout::Square,
            items: vec![
                item(Kind::Playlist, "2030"),
                item(Kind::Album, "Album • 2019"),
                item(Kind::Album, "EP • 2025"),
                item(Kind::Album, "Single • 2025"),
            ],
        };
        let latest = latest_release(&[shelf]).map(|item| item.subtitle);
        assert_eq!(latest.as_deref(), Some("EP • 2025"));
    }
}
