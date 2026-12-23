//! Everything an artist has released: albums and singles, including long "See All" lists.

use std::{
    collections::HashSet,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use anyhow::{Result, bail};

use super::YouTube;
use crate::model::{ArtistPage, Item, Link, Track};

/// How many releases are read at once.
const TOGETHER: usize = 4;

/// An album, a single or an EP, not a playlist or a video.
fn is_release(item: &Item) -> bool {
    let list = item.id.strip_prefix("VL").unwrap_or(&item.id);
    item.id.starts_with("MPREb") || list.starts_with("OLAK5uy_")
}

/// Each song once, keeping the first of it.
fn distinct(releases: Vec<Vec<Track>>) -> Vec<Track> {
    let mut seen = HashSet::new();
    let songs = releases.into_iter().flatten();
    songs
        .filter(|track| !track.video_id.is_empty() && seen.insert(track.video_id.clone()))
        .collect()
}

impl YouTube {
    /// Every song of the artist's albums and singles, once each. Reading stops when
    /// `going` answers false.
    pub fn artist_catalog(
        &self,
        artist: &ArtistPage,
        going: impl Fn() -> bool + Sync,
    ) -> Result<Vec<Track>> {
        let mut seen = HashSet::new();
        let mut releases = Vec::new();
        for shelf in &artist.shelves {
            if !shelf.items.iter().any(is_release) {
                continue;
            }
            let mut items = shelf.items.clone();
            if let Some(link) = &shelf.see_all {
                items.extend(self.all_of(link, &going)?);
            }
            let new = items
                .into_iter()
                .filter(|item| is_release(item) && seen.insert(item.id.clone()));
            releases.extend(new);
        }
        if releases.is_empty() {
            bail!("No releases found for this artist");
        }
        let next = AtomicUsize::new(0);
        let read = Mutex::new(Vec::new());
        thread::scope(|scope| {
            for _ in 0..TOGETHER.min(releases.len()) {
                scope.spawn(|| {
                    while going() {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        let Some(release) = releases.get(at) else {
                            return;
                        };
                        let songs = self.release(release, &going);
                        let mut read = read.lock().unwrap_or_else(PoisonError::into_inner);
                        read.push((at, songs));
                    }
                });
            }
        });
        if !going() {
            bail!("cancelled");
        }
        let mut read = read.into_inner().unwrap_or_else(PoisonError::into_inner);
        read.sort_by_key(|(at, _)| *at);
        let songs: Result<Vec<_>> = read.into_iter().map(|(_, songs)| songs).collect();
        Ok(distinct(songs?))
    }

    /// Everything behind a shelf's "See All".
    fn all_of(&self, link: &Link, going: &impl Fn() -> bool) -> Result<Vec<Item>> {
        let mut part = self.browse(link)?;
        let mut items = Vec::new();
        let mut seen = HashSet::new();
        loop {
            items.extend(part.data.grid);
            items.extend(part.data.shelves.into_iter().flat_map(|shelf| shelf.items));
            let Some(token) = part.next.filter(|_| going()) else {
                return Ok(items);
            };
            if !seen.insert(token.clone()) {
                bail!("Repeated artist catalogue page");
            }
            part = self.more_browse(&token)?;
        }
    }

    fn release(&self, item: &Item, going: &impl Fn() -> bool) -> Result<Vec<Track>> {
        let songs = if item.id.starts_with("MPREb") {
            self.album(&item.id)?.tracks
        } else {
            let first = self.playlist(&item.id)?;
            let (mut songs, mut next) = (first.data.tracks, first.next);
            let mut seen = HashSet::new();
            while let Some(token) = next.filter(|_| going()) {
                if !seen.insert(token.clone()) {
                    bail!("Repeated release page");
                }
                let part = self.more_tracks(&token)?;
                songs.extend(part.data);
                next = part.next;
            }
            songs
        };
        if songs.is_empty() {
            bail!("Couldn’t load {}", item.title);
        }
        Ok(songs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_song_on_two_releases_is_listed_once() {
        let song = |id: &str| Track {
            video_id: id.to_owned(),
            ..Track::default()
        };
        let all = distinct(vec![
            vec![song("a"), song("b")],
            vec![song("b"), song(""), song("c")],
        ]);
        let ids: Vec<&str> = all.iter().map(|track| track.video_id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c"]);
    }
}
