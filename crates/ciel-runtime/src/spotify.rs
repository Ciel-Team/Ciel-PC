//! A Spotify song looked up on YouTube Music. What is found is kept, so a song is only ever
//! searched for once: a connection that sends many searches at once is refused.

use anyhow::Result;
use ciel_core::{matching::Recording, model::Track};
use serde_json::json;

use crate::online::Online;

const KEPT: &str = "spotify.songs";

/// The YouTube Music song found before for the Spotify one with this id.
pub fn remembered(online: &Online, id: &str) -> Option<Track> {
    let kept = online.store().extension.get(KEPT)?.get(id)?.clone();
    serde_json::from_value(kept).ok()
}

fn remember(online: &Online, id: &str, song: &Track) {
    let mut store = online.store();
    let mut all = store
        .extension
        .get(KEPT)
        .cloned()
        .unwrap_or_else(|| json!({}));
    all[id] = json!(song);
    store.extension.set(KEPT, all);
    if let Err(problem) = store.extension.save() {
        eprintln!("spotify: {problem:#}");
    }
}

/// The same recording, or else YouTube Music's first result, like version 2.
pub fn find(online: &Online, wanted: &Track) -> Result<Option<Track>> {
    if let Some(song) = remembered(online, &wanted.video_id) {
        return Ok(Some(song));
    }
    let words = format!("{} {}", wanted.title, wanted.artist_line());
    let found = online.youtube()?.search_songs(&words)?;
    let first = found.first().cloned();
    let song = Recording::from(wanted).best(found).or(first);
    if let Some(song) = &song {
        remember(online, &wanted.video_id, song);
    }
    Ok(song)
}

#[cfg(test)]
mod tests {
    use ciel_core::store::{Library, Store};

    use super::*;

    #[test]
    fn a_song_found_once_is_not_searched_for_again() {
        let folder = std::env::temp_dir().join(format!("ciel-spotify-{}", std::process::id()));
        let library = Library::open(&folder, Some(folder.join("Music"))).unwrap();
        let online = Online::new(&folder, Store::open(&folder, &library).unwrap());
        let song = |id: &str| Track {
            video_id: id.into(),
            ..Track::default()
        };
        remember(&online, "spotify:a", &song("dQw4w9WgXcQ"));
        // Nothing here reaches YouTube: the kept song answers.
        let found = find(&online, &song("spotify:a")).unwrap();
        assert_eq!(found, Some(song("dQw4w9WgXcQ")));
        drop(online);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
