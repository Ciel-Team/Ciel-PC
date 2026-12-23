//! A Spotify song looked up on YouTube Music.

use anyhow::Result;
use ciel_core::{matching::Recording, model::Track, youtube::YouTube};

/// The same recording, or else YouTube Music's first result, like version 2.
pub fn find(youtube: &YouTube, wanted: &Track) -> Result<Option<Track>> {
    let words = format!("{} {}", wanted.title, wanted.artist_line());
    let found = youtube.search_songs(&words)?;
    let first = found.first().cloned();
    Ok(Recording::from(wanted).best(found).or(first))
}
