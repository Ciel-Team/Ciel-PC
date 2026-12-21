//! Home's "Picked for you", as today's livePicks.ts builds and plays it.

use std::collections::HashSet;

use anyhow::{Result, ensure};

use crate::{
    model::{ArtistPage, Item, Kind, Shelf, Track},
    moods::{self, Mood},
    youtube::YouTube,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickKind {
    Release,
    Personal,
    Mood,
    Similar,
    Artist,
    Mix,
    Discovery,
}

#[derive(Clone)]
pub struct Pick {
    pub kind: PickKind,
    pub title: String,
    pub eyebrow: String,
    pub subtitle: String,
    /// Who a new release is by.
    pub artist: String,
    pub image: Option<String>,
    pub id: Option<String>,
    pub mood: Option<&'static Mood>,
    /// Songs whose radio it plays.
    pub seeds: Vec<Track>,
    /// An artist's own songs, shuffled when it plays.
    pub tracks: Vec<Track>,
}

/// Until this many songs were played, the artists picked on the welcome screen lead.
pub const FEW_PLAYED: usize = 5;

/// How many artists get a card: 2.x and the phone stop at three; asked for more here.
pub const ARTISTS: usize = 6;

/// Up to `ARTISTS` artists to feature: from what was played and the welcome's picks (those
/// first while little was played), then from the feed.
pub fn artists(history: &[Track], chosen: &[String], shelves: &[Shelf]) -> Vec<String> {
    let played = history
        .iter()
        .flat_map(|track| &track.artists)
        .filter_map(|artist| artist.id.clone());
    let played: Vec<String> = match history.len() < FEW_PLAYED {
        true => chosen.iter().cloned().chain(played).collect(),
        false => played.chain(chosen.iter().cloned()).collect(),
    };
    let shown = shelves
        .iter()
        .flat_map(|shelf| &shelf.items)
        .flat_map(|item| {
            let own = (item.kind == Kind::Artist).then(|| item.id.clone());
            own.into_iter()
                .chain(item.artists.iter().filter_map(|a| a.id.clone()))
        });
    let mut seen = HashSet::new();
    played
        .into_iter()
        .chain(shown)
        .filter(|id| id.starts_with("UC") && seen.insert(id.clone()))
        .take(ARTISTS)
        .collect()
}

pub(crate) fn year(text: &str) -> i32 {
    let words = text.split(|c: char| !c.is_ascii_digit());
    let years = words.filter(|w| w.len() == 4 && (w.starts_with("19") || w.starts_with("20")));
    years
        .filter_map(|w| w.parse().ok())
        .next_back()
        .unwrap_or(0)
}

fn pick(kind: PickKind, title: impl Into<String>, eyebrow: impl Into<String>) -> Pick {
    Pick {
        kind,
        title: title.into(),
        eyebrow: eyebrow.into(),
        subtitle: String::new(),
        artist: String::new(),
        image: None,
        id: None,
        mood: None,
        seeds: Vec::new(),
        tracks: Vec::new(),
    }
}

/// The cards, in today's order: a new release, your station, a mood, the artists,
/// a new release mix, then the discovery station.
pub fn build(
    shelves: &[Shelf],
    history: &[Track],
    artists: &[ArtistPage],
    mood: &'static Mood,
) -> Vec<Pick> {
    let items = || shelves.iter().flat_map(|shelf| &shelf.items);
    let mixes: Vec<&Item> = items()
        .filter(|item| {
            item.kind == Kind::Playlist && item.id.trim_start_matches("VL").starts_with("RDTMAK")
        })
        .collect();
    let mix_titled = |word: &str| {
        mixes
            .iter()
            .find(|item| item.title.to_lowercase().contains(word))
    };
    let seed = history
        .first()
        .or_else(|| artists.iter().find_map(|a| a.top_songs.first()));
    let mut seeds: Vec<Track> = history.iter().take(12).cloned().collect();
    seeds.extend(
        artists
            .first()
            .into_iter()
            .flat_map(|a| a.top_songs.iter().take(5).cloned()),
    );
    let mut picks = Vec::new();
    let mut used = HashSet::new();

    let releases = artists.iter().flat_map(|artist| {
        let first = artist
            .shelves
            .iter()
            .filter_map(|shelf| shelf.items.first());
        first
            .filter(|item| item.kind == Kind::Album)
            .map(move |item| (item, artist))
    });
    let single = |item: &Item| item.subtitle.contains("Single") || item.subtitle.contains("EP");
    // The newest first, and a single or EP before an album of the same year.
    if let Some((item, artist)) =
        releases.max_by_key(|(item, _)| (year(&item.subtitle), single(item)))
    {
        let mut release = pick(
            PickKind::Release,
            &item.title,
            format!("New from {}", artist.name),
        );
        release.subtitle = item.subtitle.clone();
        release.artist = artist.name.clone();
        release.image = item.thumbnail.clone();
        release.id = Some(item.id.clone());
        used.insert(artist.name.to_lowercase());
        picks.push(release);
    }
    let personal = mixes
        .iter()
        .find(|item| item.title.to_lowercase().contains("supermix"));
    if personal.is_some() || seed.is_some() {
        let mut station = pick(PickKind::Personal, "Your Station", "Made for you");
        station.id = personal.map(|item| item.id.clone());
        station.seeds = seeds.clone();
        picks.push(station);
    }
    let mut feeling = pick(PickKind::Mood, mood.title, "Mood for you");
    feeling.subtitle = mood.line().into();
    feeling.mood = Some(mood);
    picks.push(feeling);
    let mut first_artist = true;
    for artist in artists {
        if artist.top_songs.is_empty() || !used.insert(artist.name.to_lowercase()) {
            continue;
        }
        let (kind, title) = match first_artist {
            true => (PickKind::Similar, format!("{} & Similar", artist.name)),
            false => (PickKind::Artist, artist.name.clone()),
        };
        first_artist = false;
        let mut card = pick(kind, title, format!("Featuring {}", artist.name));
        card.image = artist
            .hero_image
            .clone()
            .or_else(|| artist.top_songs[0].thumbnail.clone());
        card.id = Some(artist.id.clone());
        card.seeds = vec![artist.top_songs[0].clone()];
        card.tracks = artist.top_songs.clone();
        picks.push(card);
    }
    if let Some(mix) = mix_titled("new release") {
        let mut card = pick(PickKind::Mix, &mix.title, "Made for you");
        card.subtitle = mix.subtitle.clone();
        card.image = mix.thumbnail.clone();
        card.id = Some(mix.id.clone());
        picks.push(card);
    }
    let discover = mix_titled("discover");
    if discover.is_some() || seed.is_some() {
        let mut station = pick(PickKind::Discovery, "Discovery Station", "Made for you");
        station.id = discover.map(|item| item.id.clone());
        station.seeds = seeds;
        picks.push(station);
    }
    picks
}

/// What a card plays: an artist's songs shuffled, a mix as it is, or a fresh station
/// from the mix and the radio of two of its songs. At most 60, each once.
pub fn tracks(youtube: &YouTube, pick: &Pick) -> Result<Vec<Track>> {
    if let Some(mood) = pick.mood {
        return moods::mix(youtube, mood);
    }
    if pick.kind == PickKind::Artist && !pick.tracks.is_empty() {
        let mut tracks = pick.tracks.clone();
        fastrand::shuffle(&mut tracks);
        return Ok(tracks);
    }
    let has_mix = matches!(
        pick.kind,
        PickKind::Personal | PickKind::Discovery | PickKind::Mix
    );
    let mix = match (&pick.id, has_mix) {
        (Some(id), true) => youtube
            .playlist(id)
            .map(|p| p.data.tracks)
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    if pick.kind == PickKind::Mix && !mix.is_empty() {
        return Ok(once_each(mix));
    }
    let fresh = matches!(pick.kind, PickKind::Personal | PickKind::Discovery);
    let mut seeds = once_each(pick.seeds.clone());
    if fresh {
        fastrand::shuffle(&mut seeds);
    }
    seeds.truncate(if fresh { 2 } else { 1 });
    let radio: Vec<Track> = seeds
        .into_iter()
        .filter_map(|seed| {
            let radio = youtube.radio(&seed.video_id).ok()?;
            Some(std::iter::once(seed).chain(radio.candidates.into_iter().map(|c| c.track)))
        })
        .flatten()
        .collect();
    let mut tracks = if fresh {
        let mut all: Vec<Track> = mix.into_iter().chain(radio.into_iter().take(30)).collect();
        fastrand::shuffle(&mut all);
        all
    } else {
        radio.into_iter().chain(mix).collect()
    };
    tracks = once_each(tracks);
    ensure!(!tracks.is_empty(), "Couldn’t load {}", pick.title);
    tracks.truncate(60);
    Ok(tracks)
}

fn once_each(tracks: Vec<Track>) -> Vec<Track> {
    let mut seen = HashSet::new();
    tracks
        .into_iter()
        .filter(|track| !track.video_id.is_empty() && seen.insert(track.video_id.clone()))
        .collect()
}
