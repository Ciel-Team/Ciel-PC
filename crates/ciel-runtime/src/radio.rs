//! Radio: stations started lately, your mixes, and stations from a country's chart.

use std::{
    collections::HashSet,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

use anyhow::{Context, Result};
use ciel_core::{
    model::{Item, Kind, Link, Track},
    player::{Move, Source, SourceKind},
    youtube::{ChartSong, YouTube},
};
use serde::{Deserialize, Serialize};

use crate::{Runtime, online::Online};

/// Version 2 kept these in browser storage, not in a file.
const KEY: &str = "radioStations";
const KEPT: usize = 12;
/// How many songs seed a station or come from the chart, one for each artist.
const SHOWN: usize = 6;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Station {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub artwork: Option<String>,
    #[serde(flatten)]
    pub what: What,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum What {
    Song {
        track: Track,
    },
    Mix {
        #[serde(rename = "playlistId")]
        playlist: String,
    },
    Country {
        country: String,
        chart: ChartSong,
    },
}

impl Station {
    pub fn song(track: Track) -> Self {
        Self {
            id: format!("song:{}", track.video_id),
            title: track.title.clone(),
            artist: track.artist_line(),
            artwork: track.thumbnail.clone(),
            what: What::Song { track },
        }
    }

    pub fn mix(mix: &Item) -> Self {
        Self {
            id: format!("mix:{}", mix.id),
            title: mix.title.clone(),
            artist: mix.subtitle.clone(),
            artwork: mix.thumbnail.clone(),
            what: What::Mix {
                playlist: mix.id.clone(),
            },
        }
    }

    pub fn chart(country: &str, chart: ChartSong) -> Self {
        Self {
            id: format!("country:{country}:{}", chart.id),
            title: chart.title.clone(),
            artist: chart.artist.clone(),
            artwork: Some(chart.artwork.clone()),
            what: What::Country {
                country: country.into(),
                chart,
            },
        }
    }
}

pub fn recent(online: &Online) -> Vec<Station> {
    let saved = online.store().settings.get(KEY).cloned();
    let saved = saved.and_then(|all| serde_json::from_value::<Vec<serde_json::Value>>(all).ok());
    let saved = saved.unwrap_or_default().into_iter();
    saved
        .filter_map(|one| serde_json::from_value(one).ok())
        .collect()
}

fn remember(online: &Online, station: Station) {
    let stations = with(recent(online), station);
    online.keep(KEY, serde_json::json!(stations));
}

fn with(before: Vec<Station>, station: Station) -> Vec<Station> {
    let others = before.into_iter().filter(|other| other.id != station.id);
    let mut stations = vec![station.clone()];
    stations.extend(others.take(KEPT - 1));
    stations
}

/// One song from each of the last six artists listened to.
pub fn seeds(recent: impl IntoIterator<Item = Track>) -> Vec<Track> {
    let mut artists = HashSet::new();
    let fits = |track: &Track| track.video_id.len() == 11;
    recent
        .into_iter()
        .filter(|track| {
            let artist = track.artists.first().map_or(&track.video_id, |a| &a.name);
            fits(track) && artists.insert(artist.to_lowercase())
        })
        .take(SHOWN)
        .collect()
}

/// The top songs of a country, one for each artist.
pub fn charts(youtube: &YouTube, country: &str) -> Result<Vec<ChartSong>> {
    let mut chart = youtube.in_country(country).chart(country)?;
    let mut artists = HashSet::new();
    chart.retain(|song| artists.insert(song.artist.clone()));
    chart.truncate(SHOWN);
    Ok(chart)
}

/// Your mixes the way Ciel's Android Radio screen groups them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mixes {
    pub stations: Vec<Item>,
    pub yours: Vec<Item>,
    pub moods: Vec<(String, Vec<Item>)>,
}

pub fn mixes(youtube: &YouTube) -> Result<Mixes> {
    let link = Link {
        browse_id: "FEmusic_mixed_for_you".into(),
        params: None,
    };
    let page = youtube.browse(&link)?.data;
    let shelves = page.shelves.into_iter().flat_map(|shelf| shelf.items);
    Ok(group(page.grid.into_iter().chain(shelves)))
}

/// Signature mixes first, then "X Supermix" and "X Mix 2" grouped under X, then the rest
/// as made for you.
fn group(items: impl Iterator<Item = Item>) -> Mixes {
    const SIGNATURES: [&str; 6] = [
        "my supermix",
        "discover mix",
        "new release mix",
        "replay mix",
        "archive mix",
        "liked music",
    ];
    let mut stations: Vec<(usize, Item)> = Vec::new();
    let mut moods: Vec<(String, Vec<(u32, Item)>)> = Vec::new();
    let mut mixes = Mixes::default();
    let mut seen = HashSet::new();
    for item in items {
        if item.kind != Kind::Playlist || !seen.insert(item.id.clone()) {
            continue;
        }
        let title = item.title.trim().to_owned();
        let lower = title.to_lowercase();
        if let Some(rank) = SIGNATURES.iter().position(|s| *s == lower) {
            stations.push((rank, item));
            continue;
        }
        let supermix = lower.strip_suffix(" supermix").map(|name| (name.len(), 0));
        let numbered = numbered_mix(&lower).filter(|(name, _)| lower[..*name].trim() != "my");
        match supermix.or(numbered) {
            Some((end, rank)) => {
                let name = title.get(..end).unwrap_or(&title).trim().to_owned();
                let at = moods
                    .iter()
                    .position(|(n, _)| n.to_lowercase() == name.to_lowercase());
                let at = at.unwrap_or_else(|| {
                    moods.push((name, Vec::new()));
                    moods.len() - 1
                });
                moods[at].1.push((rank, item));
            }
            None => mixes.yours.push(item),
        }
    }
    stations.sort_by_key(|(rank, _)| *rank);
    mixes.stations = stations.into_iter().map(|(_, item)| item).collect();
    mixes.moods = moods
        .into_iter()
        .map(|(name, mut items)| {
            items.sort_by_key(|(rank, _)| *rank);
            (name, items.into_iter().map(|(_, item)| item).collect())
        })
        .collect();
    mixes
}

/// For "chill mix 2": where "chill" ends, and the number 2.
fn numbered_mix(lower: &str) -> Option<(usize, u32)> {
    let digits = lower.trim_end_matches(|c: char| c.is_ascii_digit());
    let number = lower[digits.len()..].parse().ok()?;
    let name = digits.trim_end().strip_suffix("mix")?;
    let name = name.strip_suffix(|c: char| c.is_whitespace())?;
    Some((name.trim_end().len(), number))
}

/// The chart starting after this song and wrapping around to just before it.
fn after(mut chart: Vec<ChartSong>, chosen: &ChartSong) -> Vec<ChartSong> {
    if let Some(at) = chart.iter().position(|song| song.id == chosen.id) {
        chart.rotate_left(at);
        chart.remove(0);
    }
    chart
}

impl Runtime {
    /// Starts a station and adds it to the recent ones. Slow: waits for YouTube, and for
    /// a chart until all of it is queued.
    pub fn start_station(&self, station: Station) -> Result<()> {
        match station.what.clone() {
            What::Song { track } => {
                self.player().start_radio(track);
                remember(self.online(), station);
            }
            What::Mix { playlist } => {
                let tracks = self.online().youtube()?.playlist(&playlist)?.data.tracks;
                anyhow::ensure!(!tracks.is_empty(), "this mix is empty");
                let source = Source {
                    title: station.title.clone(),
                    kind: SourceKind::Radio,
                    id: Some(playlist),
                };
                self.play_list(tracks, 0, source);
                remember(self.online(), station);
            }
            What::Country { country, chart } => self.play_chart(station, &country, &chart)?,
        }
        Ok(())
    }

    /// Plays a song of the chart, then queues the rest of the chart from there as
    /// each is found, until something else is played.
    fn play_chart(&self, station: Station, country: &str, chosen: &ChartSong) -> Result<()> {
        let youtube = self.online().youtube()?.in_country(country);
        let chart = youtube.chart(country)?;
        let first = youtube
            .chart_track(chosen)?
            .context("YouTube doesn’t have this song")?;
        let source = Source {
            title: format!("Radio · {country}"),
            kind: SourceKind::Radio,
            // A new one each time, so restarting a station does not fill it twice.
            id: Some(format!("country-radio:{country}:{}", ciel_core::unix_ms())),
        };
        self.play_list(vec![first], 0, source.clone());
        remember(self.online(), station);
        let playing = Arc::new(AtomicBool::new(true));
        for song in after(chart, chosen) {
            if !playing.load(Relaxed) {
                break;
            }
            let Ok(Some(track)) = youtube.chart_track(&song) else {
                continue;
            };
            let (playing, source) = (playing.clone(), source.clone());
            self.player().edit(move |queue, _| {
                playing.store(queue.follow(track, &source), Relaxed);
                Move::Stay
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str) -> ChartSong {
        ChartSong {
            id: id.into(),
            title: id.into(),
            artist: "Ann".into(),
            artwork: String::new(),
        }
    }

    fn mix(title: &str) -> Item {
        Item {
            kind: Kind::Playlist,
            id: title.into(),
            title: title.into(),
            ..Item::default()
        }
    }

    #[test]
    fn keeps_the_newest_twelve_once_each() {
        let mut kept = Vec::new();
        for number in (0..14).chain([5]) {
            kept = with(kept, Station::chart("US", song(&number.to_string())));
        }
        assert_eq!(kept.len(), KEPT);
        assert_eq!(kept[0].title, "5");
        let fives = kept.iter().filter(|station| station.title == "5").count();
        assert_eq!(fives, 1);
    }

    #[test]
    fn saves_every_kind_under_2x_names() {
        let track = Track {
            video_id: "abcdefghijk".into(),
            ..Track::default()
        };
        let mix = Station::mix(&mix("RD1"));
        let saved = serde_json::json!(mix);
        assert_eq!(
            (&saved["type"], &saved["playlistId"]),
            (&"mix".into(), &"RD1".into())
        );
        for station in [mix, Station::song(track), Station::chart("SE", song("1"))] {
            let saved = serde_json::json!(station);
            assert_eq!(serde_json::from_value::<Station>(saved).unwrap(), station);
        }
    }

    #[test]
    fn a_station_goes_round_the_chart() {
        let ids = |songs: Vec<ChartSong>| songs.into_iter().map(|s| s.id).collect::<String>();
        let chart: Vec<_> = ["a", "b", "c", "d"].map(song).into();
        assert_eq!(ids(after(chart.clone(), &song("c"))), "dab");
        assert_eq!(ids(after(chart, &song("gone"))), "abcd");
    }

    #[test]
    fn seeds_take_one_song_an_artist_in_order() {
        let song = |id: &str, artist: &str| Track {
            video_id: id.into(),
            artists: vec![ciel_core::model::Named {
                name: artist.into(),
                id: None,
            }],
            ..Track::default()
        };
        // Replay songs first, then YouTube's; repeated artists and local files are
        // skipped.
        let heard = vec![
            song("aaaaaaaaaaa", "Ari"),
            song("bbbbbbbbbbb", "ari"),
            song("C:/x.flac", "Bo"),
            song("ccccccccccc", "Ari"),
            song("ddddddddddd", "Cy"),
        ];
        let ids: Vec<_> = seeds(heard).into_iter().map(|t| t.video_id).collect();
        assert_eq!(ids, ["aaaaaaaaaaa", "ddddddddddd"]);
    }

    #[test]
    fn mixes_are_grouped_as_on_android() {
        let titles = [
            "Discover Mix",
            "Chill Mix 2",
            "My Supermix",
            "Focus",
            "Chill Supermix",
            "My Mix 1",
            "Chill Mix 1",
        ];
        let mixes = group(titles.into_iter().map(mix));
        let ids = |items: &[Item]| items.iter().map(|i| i.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&mixes.stations), ["My Supermix", "Discover Mix"]);
        assert_eq!(ids(&mixes.yours), ["Focus", "My Mix 1"]);
        assert_eq!(mixes.moods.len(), 1);
        assert_eq!(mixes.moods[0].0, "Chill");
        assert_eq!(
            ids(&mixes.moods[0].1),
            ["Chill Supermix", "Chill Mix 1", "Chill Mix 2"]
        );
    }
}
