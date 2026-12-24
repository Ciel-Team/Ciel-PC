//! Album and playlist pages.

use std::sync::Arc;

use ciel_core::{
    links::{self, Preview},
    model::{ListPage, Track},
    player::SourceKind,
};
use ciel_runtime::own_library;
use dioxus::prelude::*;

use super::kept::Kept;
use crate::i18n::{fill, tr};
use crate::{
    actions,
    icons::Icon,
    load::{Kept as Cache, Load, use_page},
    nav::use_nav,
    state::{SavedChanged, use_runtime},
    ui::{
        album_actions::{AlbumActions, Order, matching, sorted},
        detail::{DeletePlaylist, DetailHeader, FOOTER},
        motion::{Moving, Of},
        shelf::ShelfRow,
        states::{Failed, Loading},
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

#[component]
fn Fetched(id: String) -> Element {
    let runtime = use_runtime();
    let cache = use_context::<Cache>();
    let mut changed = use_context::<SavedChanged>().0;
    let key = format!("playlist {id}");
    let (page, again) = use_page(key.clone(), move |online| {
        let part = online.youtube()?.playlist(&id)?;
        Ok((Arc::new(part.data), part.next))
    });
    // The pages kept from before still show what was there.
    let forget = use_callback(move |()| {
        cache.borrow_mut().remove(&key);
        cache.borrow_mut().remove("library Playlists");
    });
    let edited = use_callback(move |account: bool| {
        if account {
            forget.call(());
            again.call(());
        }
        changed += 1;
    });
    // Read so a new name or cover shows at once.
    changed();
    rsx! {
        match page {
            Load::Waiting => rsx! { Loading {} },
            Load::Failed(why) => rsx! { Failed { why: why.to_string(), again } },
            Load::Ready(part) => {
                let mut page = part.0.clone();
                if let Some(look) = own_library::look(runtime.online(), &page.id) {
                    look.dress(Arc::make_mut(&mut page));
                }
                rsx! {
                    List {
                        key: "{page.id}",
                        page,
                        next: part.1.clone(),
                        onedit: edited,
                        onchanged: forget,
                    }
                }
            }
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

/// Moves the row at `from` to `to`, and gives the one it now sits before.
fn moved<T>(rows: &mut Vec<T>, from: usize, to: usize) -> Option<&T> {
    let row = rows.remove(from);
    rows.insert(to, row);
    rows.get(to + 1)
}

/// Playlist, loading more as you scroll.
#[component]
fn List(
    page: ReadSignal<Arc<ListPage>>,
    next: Option<String>,
    onedit: EventHandler<bool>,
    /// The account's copy changed: deleted, or put in another order.
    onchanged: EventHandler<()>,
) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let nav = use_nav();
    let mut deleting = use_signal(|| false);
    // Rows dragged here, in turn, over the order the page came in.
    let mut moves = use_signal(Vec::<(usize, usize)>::new);
    let mut rest = use_signal(Vec::new);
    let mut token = use_signal(|| next);
    let mut busy = use_signal(|| false);
    let mut failed = use_signal(|| false);
    use_page_tint(use_artwork_color(page().thumbnail.clone()));
    let load = use_callback({
        let runtime = runtime.clone();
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
    for &(start, end) in moves.read().iter() {
        moved(&mut tracks, start, end);
    }
    let owned = page_now.owned;
    let reorder = use_callback({
        let runtime = runtime.clone();
        let tracks = tracks.clone();
        move |(start, end): (usize, usize)| {
            let mut order = tracks.clone();
            let next = moved(&mut order, start, end).cloned();
            // shortcut: with more songs still to load, the last row shown is not the end,
            // so nothing is dropped there until they have.
            if next.is_none() && token.peek().is_some() {
                return;
            }
            let Some(row) = order[end].removal.clone() else {
                return;
            };
            let before = next.and_then(|track| track.removal.clone());
            moves.write().push((start, end));
            let online = runtime.online().clone();
            spawn(async move {
                let done = tokio::task::spawn_blocking(move || {
                    let before = before.as_ref().map(|b| b.set_video_id.as_str());
                    let youtube = online.youtube()?;
                    youtube.move_in_playlist(&row.playlist_id, &row.set_video_id, before)
                });
                match done.await {
                    Ok(Ok(())) => onchanged.call(()),
                    _ => {
                        moves.write().pop();
                        toasts.say(tr("Couldn’t change the playlist"));
                    }
                }
            });
        }
    });
    let delete = use_callback({
        let runtime = runtime.clone();
        move |()| {
            deleting.set(true);
            let (online, id) = (runtime.online().clone(), page.peek().id.clone());
            spawn(async move {
                let done = tokio::task::spawn_blocking(move || {
                    online.youtube()?.delete_playlist(&id)?;
                    // A cover chosen for it goes with it.
                    let gone = own_library::Look {
                        id,
                        ..Default::default()
                    };
                    own_library::set_look(&online, gone);
                    anyhow::Ok(())
                });
                match done.await {
                    Ok(Ok(())) => {
                        onchanged.call(());
                        nav.back();
                    }
                    _ => {
                        deleting.set(false);
                        toasts.say(tr("Couldn’t delete the playlist"));
                    }
                }
            });
        }
    });
    let from = actions::source(&page_now.title, SourceKind::Playlist, Some(&page_now.id));
    let shared = page_now.clone();
    let first = tracks.first().and_then(|t| t.thumbnail.clone());
    rsx! {
        DetailHeader {
            page,
            tracks: tracks.clone(),
            from: from.clone(),
            onedit,
            extra: rsx! {
                button {
                    r#type: "button",
                    class: "grid size-9 place-items-center rounded-full bg-quaternary text-primary",
                    "aria-label": tr("Share playlist"),
                    title: tr("Share"),
                    onclick: move |_| {
                        let by = shared.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ");
                        // A generated mosaic is not a real cover; use the first song's.
                        // A cover chosen here has no address to share.
                        let cover = shared.thumbnail.clone().filter(|c| c.starts_with("https://") && !c.contains("/pl_c/"));
                        let art = cover.or_else(|| first.clone()).unwrap_or_default();
                        let about = Preview { title: &shared.title, by: &by, art: &art, album: "" };
                        if let Some(link) = links::share("playlist", &shared.id, about) {
                            actions::copy_text(&link);
                            toasts.say(tr("Link copied"));
                        }
                    },
                    Icon { name: "SquareAndArrowUp", size: 17 }
                }
                if owned {
                    DeletePlaylist { disabled: deleting(), onconfirm: delete }
                }
            },
        }
        TrackList {
            tracks: tracks.clone(),
            source: from,
            onmove: owned.then_some(reorder),
        }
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

#[cfg(test)]
mod tests {
    use super::moved;

    #[test]
    fn a_dragged_row_lands_where_it_was_dropped() {
        let mut rows = vec!['a', 'b', 'c'];
        assert_eq!(moved(&mut rows, 0, 2), None);
        assert_eq!(rows, ['b', 'c', 'a']);
        assert_eq!(moved(&mut rows, 2, 0), Some(&'b'));
        assert_eq!(rows, ['a', 'b', 'c']);
    }
}
