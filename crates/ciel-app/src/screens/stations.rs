//! The stations started lately, and those made from a country's chart.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use ciel_core::{
    model::Track,
    player::{Move, Source, SourceKind},
    youtube::ChartSong,
};
use serde::{Deserialize, Serialize};
use slint::ComponentHandle;

use super::{Screen, list};
use crate::{Item, Radio as View, Toast, online::Online};

/// 2.x keeps these in its browser's own storage, which isn't one of the files.
const KEY: &str = "radioStations";
const KEPT: usize = 12;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Station {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub artwork: Option<String>,
    #[serde(flatten)]
    pub what: What,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(super) enum What {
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
    pub(super) fn song(track: Track) -> Self {
        Self {
            id: format!("song:{}", track.video_id),
            title: track.title.clone(),
            artist: track.artist_line(),
            artwork: track.thumbnail.clone(),
            what: What::Song { track },
        }
    }

    pub(super) fn mix(mix: &Item) -> Self {
        Self {
            id: format!("mix:{}", mix.id),
            title: mix.title.to_string(),
            artist: mix.detail.to_string(),
            artwork: (!mix.art.is_empty()).then(|| mix.art.to_string()),
            what: What::Mix {
                playlist: mix.id.to_string(),
            },
        }
    }

    pub(super) fn chart(country: &str, chart: ChartSong) -> Self {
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

    pub(super) fn tile(&self) -> Item {
        Item {
            id: self.id.as_str().into(),
            title: self.title.as_str().into(),
            detail: self.artist.as_str().into(),
            art: self.artwork.as_deref().unwrap_or_default().into(),
            ..Item::default()
        }
    }
}

pub(super) fn recent(online: &Online) -> Vec<Station> {
    let saved = online.store().settings.get(KEY).cloned();
    let saved = saved.and_then(|all| serde_json::from_value::<Vec<serde_json::Value>>(all).ok());
    let saved = saved.unwrap_or_default().into_iter();
    saved
        .filter_map(|one| serde_json::from_value(one).ok())
        .collect()
}

/// Puts a station first in the list, and on the Radio page.
pub(super) fn remember(screen: &Screen, station: Station) {
    let stations = with(recent(&screen.online), station);
    let mut store = screen.online.store();
    store.settings.set(KEY, serde_json::json!(stations));
    if let Err(problem) = store.settings.save() {
        eprintln!("radio: {problem:#}");
    }
    drop(store);
    let _ = screen.window.upgrade_in_event_loop(move |app| {
        let tiles = stations.iter().map(Station::tile);
        app.global::<View>().set_recent(list(tiles));
    });
}

fn with(before: Vec<Station>, station: Station) -> Vec<Station> {
    let others = before.into_iter().filter(|other| other.id != station.id);
    let mut stations = vec![station.clone()];
    stations.extend(others.take(KEPT - 1));
    stations
}

/// Plays a song of the chart, then the rest of the chart from there.
pub(super) fn play_chart(screen: &Screen, country: &str, chosen: ChartSong) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let source = Source {
        title: format!("Radio · {country}"),
        kind: SourceKind::Radio,
        // Its own each time, so a station left and started again doesn't fill up twice.
        id: Some(format!(
            "country-radio:{country}:{}",
            now.unwrap_or_default().as_millis()
        )),
    };
    let (on, country) = (screen.clone(), country.to_owned());
    let app = screen.window.unwrap();
    let id = Station::chart(&country, chosen.clone()).id;
    app.global::<View>().set_starting(id.into());
    screen.ask(
        move |youtube| -> Result<()> {
            let youtube = youtube.in_country(&country);
            let chart = youtube.chart(&country)?;
            let first = youtube
                .chart_track(&chosen)?
                .context("YouTube doesn’t have this song")?;
            on.songs.know([first.clone()]);
            let from = source.clone();
            on.player
                .edit(move |queue, _| queue.play_list(vec![first], 0, &from));
            remember(&on, Station::chart(&country, chosen.clone()));
            let _ = on.window.upgrade_in_event_loop(|app| {
                app.global::<View>().set_starting("".into());
            });

            let playing = Arc::new(AtomicBool::new(true));
            for song in after(chart, &chosen) {
                if !playing.load(Relaxed) {
                    break;
                }
                let Ok(Some(track)) = youtube.chart_track(&song) else {
                    continue;
                };
                on.songs.know([track.clone()]);
                let (playing, source) = (playing.clone(), source.clone());
                on.player.edit(move |queue, _| {
                    playing.store(queue.follow(track, &source), Relaxed);
                    Move::Stay
                });
            }
            Ok(())
        },
        |app, done| {
            app.global::<View>().set_starting("".into());
            if let Err(problem) = done {
                eprintln!("radio: {problem:#}");
                let toast = app.global::<Toast>();
                toast.invoke_say("Couldn’t start this station".into());
            }
        },
    );
}

/// The chart from the song after this one, round to the one before it.
fn after(mut chart: Vec<ChartSong>, chosen: &ChartSong) -> Vec<ChartSong> {
    if let Some(at) = chart.iter().position(|song| song.id == chosen.id) {
        chart.rotate_left(at);
        chart.remove(0);
    }
    chart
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

    #[test]
    fn keeps_the_newest_twelve_once_each() {
        let mut kept = Vec::new();
        for number in (0..14).chain([5]) {
            kept = with(kept, Station::chart("US", song(&number.to_string())));
        }
        assert_eq!(kept.len(), KEPT);
        assert_eq!(kept[0].title, "5");
        assert_eq!(
            kept.iter().filter(|station| station.title == "5").count(),
            1
        );
    }

    #[test]
    fn saves_every_kind_under_2x_names() {
        let track = Track {
            video_id: "abcdefghijk".into(),
            ..Track::default()
        };
        let mix = Station::mix(&Item {
            id: "RD1".into(),
            ..Item::default()
        });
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
}
