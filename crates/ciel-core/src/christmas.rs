//! Home's snow and the logo's music, until the season ends.

use std::collections::HashSet;

use anyhow::{Result, ensure};

use crate::{model::Track, moods::When, youtube::YouTube};

/// Up to and including 5 January 2027.
pub fn is_on(now: When) -> bool {
    (now.year, now.month, now.day) <= (2027, 1, 5)
}

/// Up to 60 shuffled songs from three of YouTube Music's Christmas playlists.
pub fn mix(youtube: &YouTube) -> Result<Vec<Track>> {
    let mut playlists = youtube.search_playlists("Christmas hits")?;
    playlists.truncate(6);
    fastrand::shuffle(&mut playlists);
    let mut seen = HashSet::new();
    let mut tracks: Vec<Track> = playlists
        .iter()
        .take(3)
        .filter_map(|item| youtube.playlist(item.id.trim_start_matches("VL")).ok())
        .flat_map(|part| part.data.tracks)
        .filter(|track| !track.video_id.is_empty() && seen.insert(track.video_id.clone()))
        .collect();
    ensure!(!tracks.is_empty(), "no Christmas songs");
    fastrand::shuffle(&mut tracks);
    tracks.truncate(60);
    Ok(tracks)
}
