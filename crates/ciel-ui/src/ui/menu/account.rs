//! Song menu actions that need the account or the disk.

use std::{path::PathBuf, sync::Arc};

use ciel_core::model::{Named, Removal, Track};
use ciel_runtime::{Runtime, files, own_library};
use dioxus::{core::spawn_forever, prelude::*};

use super::super::toast::Toasts;
use crate::i18n::{fill, tr};

/// Likes or unlikes, saying what happened.
pub fn rate(
    runtime: Arc<Runtime>,
    track: Track,
    like: Option<bool>,
    toasts: Toasts,
    mut changed: Signal<u32>,
) {
    // Disliking the playing song skips it.
    let playing = runtime.snapshot().now.track.map(|t| t.video_id);
    if like == Some(false) && playing.as_deref() == Some(track.video_id.as_str()) {
        runtime.next();
    }
    spawn_forever(async move {
        let online = runtime.online().clone();
        let (artist, title) = (track.artist_line(), track.title.clone());
        let id = track.video_id.clone();
        let done =
            tokio::task::spawn_blocking(move || online.youtube()?.set_like(&track.video_id, like))
                .await;
        if matches!(done, Ok(Ok(()))) && like != Some(false) {
            runtime.scrobbler().love(artist, title, like.is_some());
            runtime.connect().tell_liked(&id, like.is_some());
        }
        toasts.say(match (done, like) {
            (Ok(Ok(())), Some(true)) => tr("Added to Liked Music"),
            (Ok(Ok(())), Some(false)) => tr("You won’t be recommended this"),
            (Ok(Ok(())), None) => tr("Rating removed"),
            _ => tr("YouTube Music didn’t take that"),
        });
        *changed.write() += 1;
    });
}

pub fn add_to(runtime: Arc<Runtime>, ids: Vec<String>, playlist: Named, toasts: Toasts) {
    spawn_forever(async move {
        let online = runtime.online().clone();
        let Some(id) = playlist.id else { return };
        let done =
            tokio::task::spawn_blocking(move || online.youtube()?.add_to_playlist(&id, &ids)).await;
        toasts.say(match done {
            Ok(Ok(())) => fill("Added to {name}", &[("name", &playlist.name)]),
            _ => fill("Couldn’t add to {name}", &[("name", &playlist.name)]),
        });
    });
}

/// Deletes downloads from this computer.
pub fn remove(
    runtime: Arc<Runtime>,
    paths: Vec<PathBuf>,
    said: String,
    toasts: Toasts,
    mut changed: Signal<u32>,
) {
    spawn_forever(async move {
        let Some(downloads) = runtime.downloads().cloned() else {
            return;
        };
        let done = tokio::task::spawn_blocking(move || files::delete(&downloads, &paths)).await;
        toasts.say(match done {
            Ok(Ok(())) => said,
            _ => tr("Couldn’t remove the download").to_owned(),
        });
        *changed.write() += 1;
    });
}

/// Takes a song out of the playlist it is shown in.
pub fn unlist(
    runtime: Arc<Runtime>,
    track: Track,
    row: Removal,
    toasts: Toasts,
    mut changed: Signal<u32>,
) {
    spawn_forever(async move {
        let online = runtime.online().clone();
        let done = tokio::task::spawn_blocking(move || {
            if row.playlist_id.starts_with(own_library::PLAYLIST) {
                own_library::unlist(&online, &row.playlist_id, &track.video_id);
                return anyhow::Ok(());
            }
            online
                .youtube()?
                .remove_from_playlist(&track.video_id, &row)
        })
        .await;
        toasts.say(match done {
            Ok(Ok(())) => tr("Removed from playlist"),
            _ => tr("Couldn’t remove it from the playlist"),
        });
        *changed.write() += 1;
    });
}

/// Takes a song out of the listening history.
pub fn forget(runtime: Arc<Runtime>, token: String, toasts: Toasts, mut changed: Signal<u32>) {
    spawn_forever(async move {
        let online = runtime.online().clone();
        let done =
            tokio::task::spawn_blocking(move || online.youtube()?.remove_from_history(&token))
                .await;
        toasts.say(match done {
            Ok(Ok(())) => tr("Removed from history"),
            _ => tr("Couldn’t remove it from history"),
        });
        *changed.write() += 1;
    });
}
