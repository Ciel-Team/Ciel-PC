//! Home's "Picked for you" cards: how they are built and played.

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
    /// The other artists’ pictures, beside `image` in a collage.
    pub collage: Vec<String>,
    pub id: Option<String>,
    pub mood: Option<&'static Mood>,
    /// Songs whose radio it plays.
    pub seeds: Vec<Track>,
    /// An artist's own songs, shuffled when it plays.
    pub tracks: Vec<Track>,
}

/// Until this many songs were played, the artists picked on the welcome screen lead.
pub const FEW_PLAYED: usize = 5;

/// How many artists get a card. Version 2 and the phone stop at three.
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
        collage: Vec::new(),
        id: None,
        mood: None,
        seeds: Vec::new(),
        tracks: Vec::new(),
    }
}

/// The cards, in order: a new release, your station, a mood, the artists, a new release
/// mix, then the discovery station.
pub fn build(
    shelves: &[Shelf],
    history: &[Track],
    artists: &[ArtistPage],
    mood: &'static Mood,
) -> Vec<Pick> {
    // YouTube's own mixes, which come with ids of their own shape.
    let mixes: Vec<&Item> = shelves
        .iter()
        .flat_map(|shelf| &shelf.items)
        .filter(|item| {
            item.kind == Kind::Playlist && item.id.trim_start_matches("VL").starts_with("RDTMAK")
        })
        .collect();
    let mix_titled = |word: &str| {
        let mut found = mixes.iter().copied();
        found.find(|item| item.title.to_lowercase().contains(word))
    };
    let has_seed = !history.is_empty() || artists.iter().any(|a| !a.top_songs.is_empty());
    let first_artist = artists.first().into_iter();
    let mut seeds: Vec<Track> = history.iter().take(12).cloned().collect();
    seeds.extend(first_artist.flat_map(|a| a.top_songs.iter().take(5).cloned()));

    let release = newest_release(artists);
    // The artist on the release card doesn't get a second card.
    let featured = release.as_ref().map(|card| card.artist.to_lowercase());
    let mut picks: Vec<Pick> = release.into_iter().collect();
    picks.extend(station(
        (PickKind::Personal, "Your Station"),
        mix_titled("supermix"),
        has_seed,
        &seeds,
    ));
    picks.push(mood_card(mood));
    picks.extend(artist_cards(artists, featured));
    picks.extend(mix_titled("new release").map(mix_card));
    picks.extend(station(
        (PickKind::Discovery, "Discovery Station"),
        mix_titled("discover"),
        has_seed,
        &seeds,
    ));
    picks
}

/// The newest release among the artists' first shelves.
fn newest_release(artists: &[ArtistPage]) -> Option<Pick> {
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
    // Of the same year, a single or EP comes before an album.
    let (item, artist) = releases.max_by_key(|(item, _)| (year(&item.subtitle), single(item)))?;
    let eyebrow = format!("New from {}", artist.name);
    let mut card = pick(PickKind::Release, &item.title, eyebrow);
    card.subtitle = item.subtitle.clone();
    card.artist = artist.name.clone();
    card.image = item.thumbnail.clone();
    card.id = Some(item.id.clone());
    Some(card)
}

/// A station from one of the mixes and recent songs, if there is either.
fn station(
    (kind, title): (PickKind, &str),
    mix: Option<&Item>,
    has_seed: bool,
    seeds: &[Track],
) -> Option<Pick> {
    (mix.is_some() || has_seed).then(|| {
        let mut card = pick(kind, title, "Made for you");
        card.id = mix.map(|item| item.id.clone());
        card.seeds = seeds.to_vec();
        card
    })
}

fn mood_card(mood: &'static Mood) -> Pick {
    let mut card = pick(PickKind::Mood, mood.title, "Mood for you");
    card.subtitle = mood.line().into();
    card.mood = Some(mood);
    card
}

/// A card for each artist not featured yet. The first one also shows two others.
fn artist_cards(artists: &[ArtistPage], featured: Option<String>) -> Vec<Pick> {
    let mut used: HashSet<String> = featured.into_iter().collect();
    let new = artists
        .iter()
        .filter(|a| !a.top_songs.is_empty() && used.insert(a.name.to_lowercase()));
    new.enumerate()
        .map(|(place, artist)| {
            let (kind, title) = match place {
                0 => (PickKind::Similar, format!("{} & Similar", artist.name)),
                _ => (PickKind::Artist, artist.name.clone()),
            };
            let mut card = pick(kind, title, format!("Featuring {}", artist.name));
            card.image = artist
                .hero_image
                .clone()
                .or_else(|| artist.top_songs[0].thumbnail.clone());
            card.id = Some(artist.id.clone());
            if card.kind == PickKind::Similar {
                let others = artists.iter().filter(|other| other.id != artist.id);
                let pictures = others.filter_map(|other| other.hero_image.clone());
                card.collage = pictures.take(2).collect();
            }
            card.seeds = vec![artist.top_songs[0].clone()];
            card.tracks = artist.top_songs.clone();
            card
        })
        .collect()
}

fn mix_card(mix: &Item) -> Pick {
    let mut card = pick(PickKind::Mix, &mix.title, "Made for you");
    card.subtitle = mix.subtitle.clone();
    card.image = mix.thumbnail.clone();
    card.id = Some(mix.id.clone());
    card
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
