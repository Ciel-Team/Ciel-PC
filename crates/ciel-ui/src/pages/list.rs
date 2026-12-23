//! Album and playlist pages.

use std::sync::Arc;

use ciel_core::{
    links::{self, Preview},
    model::{ListPage, Removal, Track},
    player::SourceKind,
};
use ciel_runtime::own_library;
use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::{
    actions,
    icons::Icon,
    load::{Load, use_page},
    nav::use_nav,
    state::{SavedChanged, use_runtime},
    ui::{
        album_actions::{AlbumActions, Order, matching, sorted},
        detail::{CIRCLE, DetailHeader, FOOTER, PILL},
        motion::{Moving, Of},
        shelf::ShelfRow,
        states::{Empty, Failed, Loading},
        tint::{use_artwork_color, use_page_tint},
        toast::use_toasts,
        tracks::TrackList,
    },
};

const MOTION: &str = "absolute inset-0 size-full rounded-artwork-lg object-cover opacity-0 transition-opacity duration-600 ease-in-out data-ready:opacity-100";

#[component]
pub fn Album(id: String) -> Element {
    let key = format!("album {id}");
    let (page, again) = use_page(key, move |online| {
        Ok((Arc::new(online.youtube()?.album(&id)?), None::<String>))
    });
    rsx! {
        match page {
            Load::Waiting => rsx! { Loading {} },
            Load::Failed(why) => rsx! { Failed { why: why.to_string(), again } },
            Load::Ready(page) => rsx! { Record { key: "{page.0.id}", page: page.0.clone() } },
        }
    }
}

#[component]
pub fn Playlist(id: String) -> Element {
    match id.starts_with(own_library::PLAYLIST) {
        true => rsx! { Kept { key: "{id}", id } },
        false => rsx! { Fetched { key: "{id}", id } },
    }
}

/// A playlist kept on this computer.
#[component]
fn Kept(id: String) -> Element {
    let runtime = use_runtime();
    let nav = use_nav();
    let mut confirming = use_signal(|| false);
    // Read again after a song is taken out.
    let changed = use_context::<SavedChanged>().0;
    changed();
    let Some(list) = own_library::playlist(runtime.online(), &id) else {
        return rsx! { Empty { title: "This playlist is gone", detail: "" } };
    };
    let tracks: Vec<Track> = list
        .songs
        .iter()
        .map(|song| Track {
            removal: Some(Removal {
                playlist_id: id.clone(),
                set_video_id: song.video_id.clone(),
            }),
            ..song.clone()
        })
        .collect();
    let page = Arc::new(ListPage {
        id: id.clone(),
        title: list.title.clone(),
        subtitle: "On this computer".into(),
        meta: format!("Songs: {}", tracks.len()),
        description: None,
        thumbnail: list.card().thumbnail,
        artists: Vec::new(),
        explicit: false,
        library: None,
        tracks: Vec::new(),
        playlist_id: None,
        more: Vec::new(),
    });
    let from = actions::source(&list.title, SourceKind::Playlist, Some(&id));
    rsx! {
        DetailHeader {
            page,
            tracks: tracks.clone(),
            from: from.clone(),
            extra: rsx! {
                button {
                    r#type: "button",
                    class: if confirming() { PILL } else { CIRCLE },
                    "aria-label": "Delete playlist",
                    title: "Delete playlist",
                    onblur: move |_| confirming.set(false),
                    onclick: move |_| {
                        if !*confirming.peek() {
                            confirming.set(true);
                            return;
                        }
                        own_library::delete(runtime.online(), &id);
                        nav.back();
                    },
                    Icon { name: "Xmark", size: 16 }
                    if confirming() {
                        span { "Delete Playlist" }
                    }
                }
            },
        }
        if tracks.is_empty() {
            Empty { title: "No songs yet", detail: "Add songs from any song’s menu." }
        } else {
            TrackList { tracks, source: from }
        }
    }
}

#[component]
fn Fetched(id: String) -> Element {
    let key = format!("playlist {id}");
    let (page, again) = use_page(key, move |online| {
        let part = online.youtube()?.playlist(&id)?;
        Ok((Arc::new(part.data), part.next))
    });
    rsx! {
        match page {
            Load::Waiting => rsx! { Loading {} },
            Load::Failed(why) => rsx! { Failed { why: why.to_string(), again } },
            Load::Ready(page) => rsx! {
                List { key: "{page.0.id}", page: page.0.clone(), next: page.1.clone() }
            },
        }
    }
}

/// Album: numbered songs, with sort, search and more beside Play.
#[component]
fn Record(page: ReadSignal<Arc<ListPage>>) -> Element {
    let order = use_signal(Order::default);
    let search = use_signal(|| None::<String>);
    use_page_tint(use_artwork_color(page().thumbnail.clone()));
    let page_now = page();
    let numbered: Vec<Track> = page_now
        .tracks
        .iter()
        .enumerate()
        .map(|(place, track)| Track {
            index: track.index.or(Some(place as u32 + 1)),
            ..track.clone()
        })
        .collect();
    let all = sorted(numbered, order());
    let words = search.read().clone().unwrap_or_default();
    let filtered = !words.trim().is_empty();
    let shown = match filtered {
        true => matching(&all, &words),
        false => all.clone(),
    };
    let from = actions::source(&page_now.title, SourceKind::Album, Some(&page_now.id));
    let artists = page_now
        .artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    rsx! {
        DetailHeader {
            page,
            tracks: all.clone(),
            from: from.clone(),
            motion: rsx! {
                Moving {
                    key: "{page_now.id}",
                    class: MOTION,
                    of: Of::Album { title: page_now.title.clone(), artists: artists.clone() },
                }
            },
            actions: rsx! {
                AlbumActions { page, tracks: all.clone(), order, search, matches: shown.len() }
            },
        }
        if shown.is_empty() {
            div { class: "mx-(--body-gutter) py-10 text-center type-body text-secondary",
                {fill("No songs matching “{trim}”", &[("trim", &words.trim())])}
            }
        } else {
            TrackList {
                tracks: shown,
                source: from,
                numbered: true,
                queue: filtered.then(|| all.clone()),
            }
        }
        footer { class: FOOTER,
            p { "{page_now.subtitle}" }
            p { "{page_now.meta}" }
            if !artists.is_empty() {
                p { "{artists}" }
            }
        }
        if !page_now.more.is_empty() {
            div { class: "bg-shelf pb-5",
                for (place, shelf) in page_now.more.clone().into_iter().enumerate() {
                    ShelfRow { key: "{place}-{shelf.title}", shelf }
                }
            }
        }
    }
}

/// Playlist, loading more as you scroll.
#[component]
fn List(page: ReadSignal<Arc<ListPage>>, next: Option<String>) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let mut rest = use_signal(Vec::new);
    let mut token = use_signal(|| next);
    let mut busy = use_signal(|| false);
    let mut failed = use_signal(|| false);
    use_page_tint(use_artwork_color(page().thumbnail.clone()));
    let load = use_callback({
        let runtime = runtime;
        move |()| {
            let Some(asked) = token.peek().clone() else {
                return;
            };
            if *busy.peek() {
                return;
            }
            busy.set(true);
            failed.set(false);
            let online = runtime.online().clone();
            spawn(async move {
                let got =
                    tokio::task::spawn_blocking(move || online.youtube()?.more_tracks(&asked))
                        .await;
                match got {
                    Ok(Ok(part)) => {
                        rest.write().extend(part.data);
                        token.set(part.next);
                    }
                    Ok(Err(problem)) => {
                        eprintln!("more songs: {problem:#}");
                        failed.set(true);
                    }
                    Err(problem) => {
                        eprintln!("more songs: {problem}");
                        failed.set(true);
                    }
                }
                busy.set(false);
            });
        }
    });
    let page_now = page();
    let mut tracks = page_now.tracks.clone();
    tracks.extend(rest.read().iter().cloned());
    let from = actions::source(&page_now.title, SourceKind::Playlist, Some(&page_now.id));
    let shared = page_now.clone();
    let first = tracks.first().and_then(|t| t.thumbnail.clone());
    rsx! {
        DetailHeader {
            page,
            tracks: tracks.clone(),
            from: from.clone(),
            extra: rsx! {
                button {
                    r#type: "button",
                    class: "grid size-9 place-items-center rounded-full bg-quaternary text-primary",
                    "aria-label": tr("Share playlist"),
                    title: tr("Share"),
                    onclick: move |_| {
                        let by = shared.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ");
                        // A generated mosaic is not a real cover; use the first song's.
                        let cover = shared.thumbnail.clone().filter(|c| !c.contains("/pl_c/"));
                        let art = cover.or_else(|| first.clone()).unwrap_or_default();
                        let about = Preview { title: &shared.title, by: &by, art: &art, album: "" };
                        if let Some(link) = links::share("playlist", &shared.id, about) {
                            actions::copy_text(&link);
                            toasts.say(tr("Link copied"));
                        }
                    },
                    Icon { name: "SquareAndArrowUp", size: 17 }
                }
            },
        }
        TrackList { tracks: tracks.clone(), source: from }
        if token().is_some() {
            div {
                class: "flex justify-center py-5 type-callout text-secondary",
                onvisible: move |_| if !*failed.peek() { load.call(()) },
                if failed() {
                    {tr("Couldn’t load more songs. ")}
                    button { class: "text-key", onclick: move |_| load.call(()), {tr("Retry")} }
                } else {
                    {tr("Loading more songs…")}
                }
            }
        }
        footer { class: FOOTER,
            p { "{page_now.meta}" }
        }
    }
}
