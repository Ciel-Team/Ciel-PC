//! A Spotify playlist shown as a normal playlist page. A song is looked up on YouTube Music
//! when it is about to play, or when the list is saved, never just by looking.

use std::sync::Arc;

use ciel_core::{
    model::{ListPage, Track},
    player::{Source, SourceKind},
    spotify,
    youtube::Part,
};
use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::{
    icons::Icon,
    nav::{Route, use_nav},
    pages::Header,
    spotify::Spotify,
    state::{Heard, use_runtime},
    ui::{
        detail::{CIRCLE, DetailHeader, FOOTER, PILL},
        states::{Empty, Loading},
        tint::{use_artwork_color, use_page_tint},
        toast::use_toasts,
        tracks::TrackList,
    },
};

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
    rsx! { Opened { id } }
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

#[component]
fn Opened(id: String) -> Element {
    let spotify = use_context::<Spotify>();
    let mut page = use_signal(|| None::<Result<ListPage, String>>);
    use_future(move || {
        let (spotify, id) = (
            spotify.clone(),
            id.trim_start_matches(spotify::MARK).to_owned(),
        );
        async move {
            let asked = tokio::task::spawn_blocking(move || {
                whole(&spotify, &id).map_err(|problem| format!("{problem:#}"))
            });
            let listed = asked.await;
            page.set(Some(
                listed.unwrap_or_else(|problem| Err(problem.to_string())),
            ));
        }
    });
    match &*page.read() {
        None => rsx! { Loading {} },
        Some(Err(problem)) => rsx! {
            Header { title: tr("Spotify") }
            Empty { title: tr("Couldn’t load this page"), detail: problem.clone() }
        },
        Some(Ok(list)) => rsx! { Listed { list: list.clone() } },
    }
}

#[component]
fn Listed(list: ListPage) -> Element {
    use_page_tint(use_artwork_color(list.thumbnail.clone()));
    let runtime = use_runtime();
    let heard = use_context::<Heard>();
    // A song found as it plays takes its row, which then shows as the one playing.
    let current = use_memo(move || heard.now.read().track.as_ref().map(|t| t.video_id.clone()));
    let _playing = current();
    let rows: Vec<Track> = list
        .tracks
        .iter()
        .map(|song| {
            let found = ciel_runtime::spotify::remembered(runtime.online(), &song.video_id);
            found.unwrap_or_else(|| song.clone())
        })
        .collect();
    let source = Source {
        title: list.title.clone(),
        kind: SourceKind::Playlist,
        id: Some(list.id.clone()),
    };
    let header = Arc::new(ListPage {
        tracks: Vec::new(),
        ..list.clone()
    });
    rsx! {
        DetailHeader {
            page: header,
            tracks: rows.clone(),
            from: source.clone(),
            extra: rsx! { Import { title: list.title.clone(), songs: list.tracks.clone() } },
        }
        TrackList { tracks: rows, source }
        footer { class: FOOTER,
            p { {tr("From Spotify. Songs are matched to YouTube Music by title, artist and length.")} }
        }
    }
}

/// Saves the list as a playlist, after asking: a private one on YouTube Music, or signed
/// out, one on this computer. Its songs are looked up then.
#[component]
fn Import(title: String, songs: Vec<Track>) -> Element {
    let runtime = use_runtime();
    let nav = use_nav();
    let toasts = use_toasts();
    let mut confirming = use_signal(|| false);
    // While saving: how many songs have been looked up.
    let mut making = use_signal(|| None::<usize>);
    let account = runtime.online().cookies().is_some();
    let count = songs.len();
    let label = if let Some(done) = making() {
        format!("{} {done}/{count}", tr("Importing…"))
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
            class: if confirming() || making().is_some() { PILL } else { CIRCLE },
            "aria-label": "{label}",
            title: "{label}",
            disabled: songs.is_empty() || making().is_some(),
            onblur: move |_| confirming.set(false),
            onclick: move |_| {
                if !*confirming.peek() {
                    confirming.set(true);
                    return;
                }
                confirming.set(false);
                making.set(Some(0));
                let (online, title) = (runtime.online().clone(), title.clone());
                let songs = songs.clone();
                spawn(async move {
                    let found = super::import::matched(&online, songs, |done| making.set(Some(done)));
                    let Some((songs, missing)) = found.await else {
                        making.set(None);
                        toasts.say(tr("YouTube Music isn’t answering searches. Try again later."));
                        return;
                    };
                    if missing > 0 {
                        let said = fill(" Songs not found: {missing}.", &[("missing", &missing)]);
                        toasts.say(said.trim().to_owned());
                    }
                    let made = tokio::task::spawn_blocking(move || {
                        super::import::playlist_of(&online, &title, songs, "Spotify")
                    });
                    let made = made.await;
                    making.set(None);
                    match made {
                        Ok(Ok(page)) => nav.go(Route::Playlist(page)),
                        problem => {
                            eprintln!("spotify: {problem:?}");
                            toasts.say(tr("Import failed. Try again"));
                        }
                    }
                });
            },
            Icon { name: "TextBadgePlus", size: 18 }
            if let Some(done) = making() {
                span { "{done}/{count}" }
            } else if confirming() {
                span { {tr("Make Playlist")} }
            }
        }
    }
}
