//! A Spotify playlist shown as a normal playlist page, with songs found on YouTube Music.

use std::sync::Arc;

use ciel_core::{
    model::{ListPage, Track},
    player::{Source, SourceKind},
    spotify,
    youtube::Part,
};
use ciel_runtime::own_library;
use dioxus::prelude::*;
use tokio::task::JoinSet;

use crate::i18n::{fill, tr};
use crate::{
    icons::Icon,
    nav::{Route, use_nav},
    pages::Header,
    spotify::Spotify,
    state::use_runtime,
    ui::{
        detail::{CIRCLE, DetailHeader, FOOTER, PILL},
        states::{Empty, Loading},
        tint::{use_artwork_color, use_page_tint},
        tracks::TrackList,
    },
};

/// How many songs are looked up at once, as in version 2.
const FINDERS: usize = 6;

/// The whole playlist as Spotify has it.
pub(super) fn whole(spotify: &Spotify, id: &str) -> anyhow::Result<ListPage> {
    let ask = |operation: &str, variables| spotify.ask(operation, variables);
    let Part {
        data: mut page,
        mut next,
    } = spotify::playlist(ask, id)?;
    while let Some(from) = next {
        let part = spotify::more(ask, &from)?;
        page.tracks.extend(part.data);
        next = part.next;
    }
    Ok(page)
}

/// `id` as the card had it, with Spotify's mark.
#[component]
pub fn SpotifyPlaylist(id: String) -> Element {
    let runtime = use_runtime();
    if !crate::spotify::signed_in(&runtime) {
        return rsx! { Unconnected {} };
    }
    rsx! { Matched { id } }
}

#[component]
fn Unconnected() -> Element {
    rsx! {
        Empty {
            title: tr("Sign in to Spotify"),
            detail: tr("Open Spotify in your Library to connect your account."),
        }
    }
}

/// Rows show at once; each is replaced by its YouTube Music song when found.
#[component]
fn Matched(id: String) -> Element {
    let runtime = use_runtime();
    let spotify = use_context::<Spotify>();
    let mut page = use_signal(|| None::<Result<ListPage, String>>);
    // For each song: not looked up yet, not there, or what was found.
    let mut found = use_signal(Vec::<Option<Option<Track>>>::new);
    // shortcut: looked up again on each visit; version 2 remembered them until closing.
    use_future({
        let (runtime, spotify) = (runtime, spotify);
        move || {
            let (online, spotify) = (runtime.online().clone(), spotify.clone());
            let id = id.trim_start_matches(spotify::MARK).to_owned();
            async move {
                let asked = tokio::task::spawn_blocking(move || {
                    whole(&spotify, &id).map_err(|problem| format!("{problem:#}"))
                });
                let listed = asked
                    .await
                    .unwrap_or_else(|problem| Err(problem.to_string()));
                let wanted = listed
                    .as_ref()
                    .map_or_else(|_| Vec::new(), |l| l.tracks.clone());
                found.set(vec![None; wanted.len()]);
                page.set(Some(listed));
                let mut looking = JoinSet::new();
                let mut wanted = wanted.into_iter().enumerate();
                loop {
                    while looking.len() < FINDERS
                        && let Some((at, track)) = wanted.next()
                    {
                        let online = online.clone();
                        looking.spawn_blocking(move || {
                            let youtube = online.youtube();
                            let song =
                                youtube.and_then(|y| ciel_runtime::spotify::find(&y, &track));
                            let song = song.unwrap_or_else(|problem| {
                                eprintln!("spotify: {problem:#}");
                                None
                            });
                            (at, song)
                        });
                    }
                    match looking.join_next().await {
                        Some(Ok((at, song))) => {
                            if let Some(slot) = found.write().get_mut(at) {
                                *slot = Some(song);
                            }
                        }
                        Some(Err(problem)) => eprintln!("spotify: {problem}"),
                        None => break,
                    }
                }
            }
        }
    });
    match &*page.read() {
        None => rsx! { Loading {} },
        Some(Err(problem)) => rsx! {
            Header { title: tr("Spotify") }
            Empty { title: tr("Couldn’t load this page"), detail: problem.clone() }
        },
        Some(Ok(list)) => rsx! {
            Listed { list: list.clone(), found }
        },
    }
}

#[component]
fn Listed(list: ListPage, found: ReadSignal<Vec<Option<Option<Track>>>>) -> Element {
    use_page_tint(use_artwork_color(list.thumbnail.clone()));
    let slots = found.read();
    let mut rows = Vec::with_capacity(list.tracks.len());
    let mut unavailable = Vec::with_capacity(list.tracks.len());
    for (at, spotify) in list.tracks.iter().enumerate() {
        let (row, why) = match slots.get(at) {
            Some(Some(Some(song))) => (song.clone(), None),
            Some(Some(None)) => (spotify.clone(), Some("missing")),
            _ => (spotify.clone(), Some("matching")),
        };
        rows.push(row);
        unavailable.push(why);
    }
    let playable: Vec<Track> = rows
        .iter()
        .zip(&unavailable)
        .filter(|(_, why)| why.is_none())
        .map(|(track, _)| track.clone())
        .collect();
    let count = |kind| unavailable.iter().filter(|why| **why == Some(kind)).count();
    let (matching, missing) = (count("matching"), count("missing"));
    let mut meta = vec![list.meta.clone()];
    if matching > 0 {
        let (done, all) = (rows.len() - matching, rows.len());
        meta.push(fill(
            "finding on YouTube Music, {done} of {all}",
            &[("done", &done), ("all", &all)],
        ));
    } else if missing > 0 {
        meta.push(fill(
            "{missing} not on YouTube Music",
            &[("missing", &missing)],
        ));
    }
    let source = Source {
        title: list.title.clone(),
        kind: SourceKind::Playlist,
        id: Some(list.id.clone()),
    };
    let header = Arc::new(ListPage {
        meta: meta.join(" • "),
        tracks: Vec::new(),
        ..list.clone()
    });
    let songs = playable.clone();
    rsx! {
        DetailHeader {
            page: header,
            tracks: playable,
            from: source.clone(),
            extra: rsx! { Import { title: list.title, songs, ready: matching == 0 } },
        }
        TrackList { tracks: rows, source, unavailable }
        footer { class: FOOTER,
            p { {tr("From Spotify. Songs are matched to YouTube Music by title, artist and length.")} }
        }
    }
}

/// Saves the matched songs as a playlist, after asking: a private one on YouTube Music, or
/// signed out, one on this computer.
#[component]
fn Import(title: String, songs: Vec<Track>, ready: bool) -> Element {
    let runtime = use_runtime();
    let nav = use_nav();
    let mut confirming = use_signal(|| false);
    let mut making = use_signal(|| false);
    let mut failed = use_signal(|| false);
    let account = runtime.online().cookies().is_some();
    let count = songs.len();
    let label = if !ready {
        match account {
            true => tr("Import to YouTube Music (matching…)"),
            false => tr("Import to your library (matching…)"),
        }
        .to_owned()
    } else if making() {
        tr("Importing…").to_owned()
    } else if failed() {
        tr("Import failed. Try again").to_owned()
    } else if confirming() {
        fill("Make a playlist of {count} songs?", &[("count", &count)])
    } else {
        match account {
            true => tr("Import to YouTube Music"),
            false => tr("Import to your library"),
        }
        .to_owned()
    };
    rsx! {
        button {
            r#type: "button",
            class: if confirming() { PILL } else { CIRCLE },
            "aria-label": "{label}",
            title: "{label}",
            disabled: !ready || songs.is_empty() || making(),
            onblur: move |_| confirming.set(false),
            onclick: move |_| {
                if !*confirming.peek() {
                    confirming.set(true);
                    return;
                }
                confirming.set(false);
                if !account {
                    let page = own_library::new_playlist(runtime.online(), &title, songs.clone());
                    nav.go(Route::Playlist(page));
                    return;
                }
                making.set(true);
                failed.set(false);
                let ids: Vec<String> = songs.iter().map(|song| song.video_id.clone()).collect();
                let (online, title) = (runtime.online().clone(), title.clone());
                spawn(async move {
                    let made = tokio::task::spawn_blocking(move || {
                        super::import::save(&online.youtube()?, &title, &ids)
                    });
                    match made.await {
                        Ok(Ok(id)) => nav.go(Route::Playlist(format!("VL{id}"))),
                        Ok(Err(problem)) => {
                            eprintln!("spotify: {problem:#}");
                            failed.set(true);
                        }
                        Err(problem) => eprintln!("spotify: {problem}"),
                    }
                    making.set(false);
                });
            },
            Icon { name: "TextBadgePlus", size: 18 }
            if confirming() {
                span { {tr("Make Playlist")} }
            }
        }
    }
}
