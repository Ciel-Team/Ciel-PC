//! "Open album" and "Open artist" for songs that have no link.

use std::sync::Arc;

use ciel_core::model::Track;
use ciel_runtime::Runtime;
use dioxus::{core::spawn_forever, prelude::*};

use crate::{
    nav::{Nav, Route},
    state::SearchText,
};

/// If there is no direct link, open a search instead.
fn look_for(words: String, nav: Nav, mut search: SearchText) {
    search.typed.set(words.clone());
    search.asked.set(words);
    nav.go(Route::Search);
}

/// The song's album, as its watch queue names it.
pub fn album(runtime: Arc<Runtime>, track: Track, nav: Nav, search: SearchText) {
    if let Some(id) = track.album.as_ref().and_then(|album| album.id.clone()) {
        return nav.go(Route::Album(id));
    }
    spawn_forever(async move {
        let (online, id) = (runtime.online().clone(), track.video_id.clone());
        let found = tokio::task::spawn_blocking(move || online.youtube()?.links(&id)).await;
        match found.ok().and_then(Result::ok).and_then(|t| t.album?.id) {
            Some(id) => nav.go(Route::Album(id)),
            None => look_for(
                format!("{} {}", track.title, track.artist_line()),
                nav,
                search,
            ),
        }
    });
}

/// The first artist's page: from the link, else from the queue by that name, else an
/// exact search match.
pub fn artist(runtime: Arc<Runtime>, track: Track, nav: Nav, search: SearchText) {
    let Some(credit) = track.artists.first().cloned() else {
        return;
    };
    if let Some(id) = credit.id {
        return nav.go(Route::Artist(id));
    }
    spawn_forever(async move {
        let (online, id) = (runtime.online().clone(), track.video_id);
        let name = credit.name.clone();
        let found = tokio::task::spawn_blocking(move || {
            let youtube = online.youtube().ok()?;
            let wanted = name.trim().to_lowercase();
            let stated = youtube.links(&id).ok().and_then(|track| {
                let same = |one: &str| one.trim().to_lowercase() == wanted;
                track.artists.into_iter().find(|one| same(&one.name))?.id
            });
            stated.or_else(|| youtube.artist_named(&name).ok().flatten())
        });
        match found.await.ok().flatten() {
            Some(id) => nav.go(Route::Artist(id)),
            None => look_for(credit.name, nav, search),
        }
    });
}
