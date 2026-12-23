//! Year by Year, the phone's game: pick a favourite song from each year, and the winners
//! make a playlist.

use std::collections::{BTreeMap, HashSet};

use anyhow::{Result, ensure};
use ciel_core::{model::Track, presence};
use serde::{Deserialize, Serialize};

use crate::{online::Online, own_library};

/// Longer songs are left out, unless the artist is one known for long ones.
const LONGEST: f64 = 300.0;
const LONG_IS_FINE: [&str; 27] = [
    "michael jackson",
    "queen",
    "prince",
    "the beatles",
    "led zeppelin",
    "pink floyd",
    "eagles",
    "guns n' roses",
    "whitney houston",
    "madonna",
    "elton john",
    "david bowie",
    "fleetwood mac",
    "stevie wonder",
    "bee gees",
    "abba",
    "u2",
    "bon jovi",
    "metallica",
    "nirvana",
    "bob marley",
    "elvis presley",
    "the rolling stones",
    "aerosmith",
    "ac/dc",
    "mariah carey",
    "celine dion",
];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Challenge {
    pub id: String,
    pub title: String,
    pub start: i32,
    pub end: i32,
    pub per_year: usize,
    #[serde(default)]
    pub genre: String,
    /// The page of its playlist.
    pub playlist: String,
    #[serde(default)]
    pub winners: BTreeMap<i32, Track>,
    #[serde(default)]
    pub candidates: BTreeMap<i32, Vec<Track>>,
    /// Saved to the YouTube Music account too.
    #[serde(default)]
    pub on_youtube: bool,
}

impl Challenge {
    pub fn total(&self) -> usize {
        usize::try_from(self.end - self.start + 1).unwrap_or(0)
    }

    pub fn next_year(&self) -> Option<i32> {
        (self.start..=self.end).find(|year| !self.winners.contains_key(year))
    }

    /// Takes a year's winner and gives the playlist: the winners by year, then whatever
    /// else the listener put in `held`.
    fn pick(&mut self, year: i32, song: Track, held: &[Track]) -> Vec<Track> {
        let before = self.winners.insert(year, song);
        let mut songs: Vec<Track> = self.winners.values().cloned().collect();
        let gone = before.map(|song| song.video_id);
        let added = held.iter().filter(|held| {
            gone.as_deref() != Some(&held.video_id)
                && !self.winners.values().any(|w| w.video_id == held.video_id)
        });
        songs.extend(added.cloned());
        songs
    }

    /// Of what a search found, the songs that may stand for `year`.
    fn standing(&self, year: i32, found: Vec<Track>) -> Vec<Track> {
        let mut taken: HashSet<String> = self
            .winners
            .iter()
            .filter(|(won, _)| **won != year)
            .map(|(_, song)| song.video_id.clone())
            .collect();
        found
            .into_iter()
            .filter(|song| fits(song) && taken.insert(song.video_id.clone()))
            .take(self.per_year)
            .collect()
    }
}

fn fits(song: &Track) -> bool {
    let known = |name: &str| LONG_IS_FINE.contains(&name.to_lowercase().as_str());
    song.duration_sec.is_none_or(|seconds| seconds <= LONGEST)
        || song.artists.iter().any(|artist| known(&artist.name))
}

pub fn all(online: &Online) -> Vec<Challenge> {
    own_library::read(online).challenges
}

pub fn get(online: &Online, id: &str) -> Option<Challenge> {
    all(online).into_iter().find(|one| one.id == id)
}

fn update(online: &Online, id: &str, how: impl FnOnce(&mut Challenge)) {
    let mut own = own_library::read(online);
    if let Some(one) = own.challenges.iter_mut().find(|one| one.id == id) {
        how(one);
        own_library::keep(online, &own);
    }
}

/// Starts a challenge over these years, and gives its id.
pub fn start(online: &Online, years: (i32, i32), per_year: usize, genre: &str) -> String {
    let (start, end) = (years.0.min(years.1), years.0.max(years.1));
    let genre = genre.trim();
    let span = format!("{start}–{end}");
    let name = [genre, &span].join(" ");
    let title = format!("Year by Year — {}", name.trim_start());
    let playlist = own_library::new_playlist(online, &title, Vec::new());
    let one = Challenge {
        id: presence::new_id(),
        title,
        start,
        end,
        per_year: per_year.clamp(3, 20),
        genre: genre.to_owned(),
        playlist,
        ..Challenge::default()
    };
    let id = one.id.clone();
    let mut own = own_library::read(online);
    own.challenges.insert(0, one);
    own_library::keep(online, &own);
    id
}

/// Finds a year's candidates, unless it has them. Blocks while it searches.
pub fn search(online: &Online, id: &str, year: i32) -> Result<()> {
    let Some(one) = get(online, id) else {
        return Ok(());
    };
    let had = one.candidates.get(&year);
    if had.is_some_and(|songs| songs.len() >= one.per_year) {
        return Ok(());
    }
    let asked = format!("{} {year} hits", one.genre);
    let found = online.youtube()?.search_songs(asked.trim_start())?;
    let songs = one.standing(year, found);
    ensure!(!songs.is_empty(), "No songs found for {year}.");
    update(online, id, |one| {
        one.candidates.insert(year, songs);
    });
    Ok(())
}

pub fn choose(online: &Online, id: &str, year: i32, song: Track) {
    let Some(mut one) = get(online, id) else {
        return;
    };
    let held = own_library::playlist(online, &one.playlist).map(|list| list.songs);
    let songs = one.pick(year, song, held.as_deref().unwrap_or_default());
    // A playlist the listener deleted is made again.
    if held.is_some() {
        own_library::set_songs(online, &one.playlist, songs);
    } else {
        one.playlist = own_library::new_playlist(online, &one.title, songs);
    }
    update(online, id, |kept| *kept = one);
}

/// Saves a finished challenge's winners as a private YouTube Music playlist.
pub fn save_to_youtube(online: &Online, id: &str) -> Result<()> {
    let Some(one) = get(online, id) else {
        return Ok(());
    };
    let ids: Vec<String> = one.winners.values().map(|s| s.video_id.clone()).collect();
    online.youtube()?.create_playlist(&one.title, "", &ids)?;
    update(online, id, |one| one.on_youtube = true);
    Ok(())
}

/// Removes a challenge. An unfinished one takes its playlist with it.
pub fn delete(online: &Online, id: &str) {
    if let Some(one) = get(online, id)
        && one.next_year().is_some()
    {
        own_library::delete(online, &one.playlist);
    }
    let mut own = own_library::read(online);
    own.challenges.retain(|one| one.id != id);
    own_library::keep(online, &own);
}

#[cfg(test)]
mod tests {
    use ciel_core::model::Named;

    use super::*;

    fn song(id: &str, seconds: f64, artist: &str) -> Track {
        Track {
            video_id: id.into(),
            duration_sec: Some(seconds),
            artists: vec![Named {
                name: artist.into(),
                id: None,
            }],
            ..Track::default()
        }
    }

    #[test]
    fn winners_stay_in_year_order_beside_what_was_added() {
        let mut one = Challenge {
            start: 2000,
            end: 2001,
            per_year: 3,
            ..Challenge::default()
        };
        let ids = |songs: &[Track]| songs.iter().map(|s| s.video_id.clone()).collect::<Vec<_>>();
        let held = one.pick(2001, song("b", 1.0, "x"), &[]);
        let held = one.pick(
            2000,
            song("a", 1.0, "x"),
            &[held, vec![song("mine", 1.0, "x")]].concat(),
        );
        assert_eq!(ids(&held), ["a", "b", "mine"]);
        // A year picked again drops its old winner.
        let held = one.pick(2000, song("c", 1.0, "x"), &held);
        assert_eq!(ids(&held), ["c", "b", "mine"]);
        assert_eq!(one.next_year(), None);

        // Another year's winner, a long song and a repeat cannot stand.
        let found = vec![
            song("b", 1.0, "x"),
            song("long", 400.0, "x"),
            song("epic", 400.0, "Queen"),
            song("d", 200.0, "x"),
            song("d", 200.0, "x"),
        ];
        assert_eq!(ids(&one.standing(2000, found)), ["epic", "d"]);
    }

    #[test]
    fn a_challenge_reads_back_from_the_settings_file() {
        let mut one = Challenge::default();
        one.winners.insert(1999, song("a", 1.0, "x"));
        let kept = serde_json::to_value(&one).unwrap();
        assert_eq!(Challenge::deserialize(&kept).unwrap(), one);
    }
}
