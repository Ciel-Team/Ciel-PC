//! The Radio page: find a song to start a station, or pick one started before, one of
//! your mixes, or a song from your country's chart.

use std::{
    collections::HashSet,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
};

use anyhow::Result;
use ciel_core::{
    model::{Item, Kind, Layout, Link, Shelf, Track},
    player::{Source, SourceKind},
    youtube::{ChartSong, Library, YouTube},
};
use slint::ComponentHandle;

use super::{
    Screen, card, list, pages, song,
    stations::{self, Station, What},
    tell,
};
use crate::{Account, App, Item as Row, Radio as View, Toast};

/// How many of the chart's songs show, one for each artist.
const CHARTS: usize = 6;

#[derive(Clone)]
pub struct Radio {
    screen: Screen,
    /// Counts searches, so a slow answer never covers a newer one.
    asked: Arc<AtomicU32>,
    /// This computer's, as its two letters and its name.
    country: (String, String),
    charts: Arc<Mutex<Vec<ChartSong>>>,
}

/// Your mixes the way Ciel's Android Radio screen groups them.
#[derive(Debug, Default, PartialEq)]
struct Mixes {
    stations: Vec<Item>,
    yours: Vec<Item>,
    moods: Vec<(String, Vec<Item>)>,
}

impl Radio {
    pub fn join(app: &App, screen: &Screen) -> Self {
        let radio = Self {
            screen: screen.clone(),
            asked: Arc::default(),
            country: country(),
            charts: Arc::default(),
        };
        let view = app.global::<View>();
        view.set_country(radio.country.1.as_str().into());
        let on = radio.clone();
        view.on_search(move |words| on.search(words.trim()));
        let on = radio.clone();
        view.on_play_mix(move |mix| on.play_mix(mix));
        let on = radio.clone();
        view.on_play_recent(move |id| on.play_recent(&id));
        let on = radio.clone();
        view.on_play_chart(move |id| {
            let charts = on.charts.lock().unwrap_or_else(PoisonError::into_inner);
            let country = &on.country.0;
            let station = |song: &&ChartSong| id == Station::chart(country, (*song).clone()).id;
            if let Some(song) = charts.iter().find(station) {
                stations::play_chart(&on.screen, country, song.clone());
            }
        });
        let on = radio.clone();
        view.on_retry_charts(move || on.show_charts());
        radio
    }

    pub fn show(&self, page: &str) {
        if page != "/radio" {
            return;
        }
        let app = self.screen.window.unwrap();
        let view = app.global::<View>();
        let recent = stations::recent(&self.screen.online);
        view.set_recent(list(recent.iter().map(Station::tile)));
        self.show_charts();
        // Replay's songs come first, so there are seeds without signing in too.
        let heard = self.screen.replay.this_month();
        let shown = recent.clone();
        let show_seeds = move |view: &View, seeds: &[Track]| {
            let fresh = |seed: &&Track| {
                let id = format!("song:{}", seed.video_id);
                !shown.iter().any(|station| station.id == id)
            };
            view.set_seeds(list(seeds.iter().filter(fresh).map(song)));
        };
        if !app.global::<Account>().get_signed_in() {
            let seeds = seeds(heard);
            self.screen.songs.know(seeds.clone());
            return show_seeds(&view, &seeds);
        }
        view.set_loading(true);
        let songs = self.screen.songs.clone();
        self.screen.ask(
            move |youtube| {
                let history = youtube.library(Library::Recent)?.data.tracks;
                let seeds = seeds(heard.into_iter().chain(history).collect());
                songs.know(seeds.clone());
                Ok((seeds, mixes(youtube)?))
            },
            move |app, answer| {
                let view = app.global::<View>();
                view.set_loading(false);
                let (seeds, mixes) = match answer {
                    Ok(answer) => answer,
                    Err(problem) => return tell(app, Err(problem)),
                };
                show_seeds(&view, &seeds);
                view.set_stations(list(mixes.stations.iter().map(card)));
                let shelf = |title: &str, items: Vec<Item>, layout| {
                    let shelf = Shelf {
                        title: title.into(),
                        strapline: None,
                        layout,
                        items,
                        see_all: None,
                    };
                    pages::shelf(&shelf)
                };
                let mut shelves = vec![shelf("Made for you", mixes.yours, Layout::Square)];
                let moods = mixes.moods.into_iter();
                shelves.extend(moods.map(|(title, items)| shelf(&title, items, Layout::Square)));
                shelves.retain(|shelf| slint::Model::row_count(&shelf.items) > 0);
                view.set_shelves(list(shelves));
            },
        );
    }

    fn show_charts(&self) {
        let app = self.screen.window.unwrap();
        app.global::<View>().set_charts_failed(false);
        let (radio, country) = (self.clone(), self.country.0.clone());
        self.screen.ask(
            move |youtube| youtube.in_country(&country).chart(&country),
            move |app, chart| {
                let view = app.global::<View>();
                view.set_charts_failed(chart.is_err());
                let mut artists = HashSet::new();
                let mut chart = chart.unwrap_or_default();
                chart.retain(|song| artists.insert(song.artist.clone()));
                chart.truncate(CHARTS);
                let country = &radio.country.0;
                let tiles = chart.iter().cloned();
                view.set_charts(list(tiles.map(|song| Station::chart(country, song).tile())));
                *radio.charts.lock().unwrap_or_else(PoisonError::into_inner) = chart;
            },
        );
    }

    /// Starts a station from the list of recent ones again.
    fn play_recent(&self, id: &str) {
        let recent = stations::recent(&self.screen.online);
        let Some(station) = recent.into_iter().find(|station| station.id == id) else {
            return;
        };
        let tile = station.tile();
        match station.what {
            What::Song { track } => {
                self.screen.songs.know([track.clone()]);
                self.screen.player.start_radio(track.clone());
                stations::remember(&self.screen, Station::song(track));
            }
            What::Mix { playlist } => self.play_mix(Row {
                id: playlist.into(),
                ..tile
            }),
            What::Country { country, chart } => {
                stations::play_chart(&self.screen, &country, chart);
            }
        }
    }

    fn search(&self, words: &str) {
        let app = self.screen.window.unwrap();
        let view = app.global::<View>();
        view.set_searched(words.into());
        view.set_results(list([]));
        if words.is_empty() {
            return;
        }
        view.set_searching(true);
        let number = self.asked.fetch_add(1, Relaxed) + 1;
        let (radio, words) = (self.clone(), words.to_owned());
        self.screen.ask(
            move |youtube| youtube.search_songs(&words),
            move |app, tracks| {
                if radio.asked.load(Relaxed) != number {
                    return;
                }
                let view = app.global::<View>();
                view.set_searching(false);
                match tracks {
                    Ok(tracks) => {
                        view.set_results(list(tracks.iter().map(song)));
                        radio.screen.songs.know(tracks);
                    }
                    Err(problem) => tell(app, Err(problem)),
                }
            },
        );
    }

    fn play_mix(&self, mix: Row) {
        let (screen, id) = (self.screen.clone(), mix.id.to_string());
        let source = Source {
            title: mix.title.to_string(),
            kind: SourceKind::Radio,
            id: Some(id.clone()),
        };
        let app = self.screen.window.unwrap();
        app.global::<View>().set_starting(mix.id.clone());
        self.screen.ask(
            move |youtube| youtube.playlist(&id),
            move |app, page| {
                app.global::<View>().set_starting("".into());
                let tracks = page.map(|page| page.data.tracks).unwrap_or_default();
                if tracks.is_empty() {
                    let toast = app.global::<Toast>();
                    return toast.invoke_say("Couldn’t start this mix".into());
                }
                screen
                    .player
                    .edit(move |queue, _| queue.play_list(tracks, 0, &source));
                stations::remember(&screen, Station::mix(&mix));
            },
        );
    }
}

fn country() -> (String, String) {
    #[cfg(windows)]
    if let Some(country) = ciel_platform::windows::country() {
        return country;
    }
    ("US".into(), "United States".into())
}

/// One song from each of the last six artists listened to, Replay's then YouTube's, as today.
fn seeds(recent: Vec<Track>) -> Vec<Track> {
    let mut artists = HashSet::new();
    let fits = |track: &Track| track.video_id.len() == 11;
    recent
        .into_iter()
        .filter(|track| {
            let artist = track.artists.first().map_or(&track.video_id, |a| &a.name);
            fits(track) && artists.insert(artist.to_lowercase())
        })
        .take(6)
        .collect()
}

fn mixes(youtube: &YouTube) -> Result<Mixes> {
    let link = Link {
        browse_id: "FEmusic_mixed_for_you".into(),
        params: None,
    };
    let page = youtube.browse(&link)?.data;
    let shelves = page.shelves.into_iter().flat_map(|shelf| shelf.items);
    Ok(group(page.grid.into_iter().chain(shelves)))
}

/// Today's groupRadioMixes: the signature mixes first, then "X Supermix" and "X Mix 2"
/// gathered by X, and the rest as made for you.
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
                let name = title[..end].trim().to_owned();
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

/// "chill mix 2" → where "chill" ends, and 2.
fn numbered_mix(lower: &str) -> Option<(usize, u32)> {
    let digits = lower.trim_end_matches(|c: char| c.is_ascii_digit());
    let number = lower[digits.len()..].parse().ok()?;
    let name = digits.trim_end().strip_suffix("mix")?;
    let name = name.strip_suffix(|c: char| c.is_whitespace())?;
    Some((name.trim_end().len(), number))
}

#[cfg(test)]
mod tests {
    use ciel_core::model::{Item, Kind};

    fn mix(title: &str) -> Item {
        Item {
            kind: Kind::Playlist,
            id: title.into(),
            title: title.into(),
            subtitle: String::new(),
            artists: Vec::new(),
            album: None,
            thumbnail: None,
            wide: false,
            duration_sec: None,
            explicit: false,
        }
    }

    #[test]
    fn seeds_take_one_song_an_artist_in_order() {
        let song = |id: &str, artist: &str| ciel_core::model::Track {
            video_id: id.into(),
            artists: vec![ciel_core::model::Named {
                name: artist.into(),
                id: None,
            }],
            ..ciel_core::model::Track::default()
        };
        // Replay's first, then YouTube's; a repeated artist or a file is passed over.
        let heard = vec![
            song("aaaaaaaaaaa", "Ari"),
            song("bbbbbbbbbbb", "ari"),
            song("C:/x.flac", "Bo"),
        ];
        let history = vec![song("ccccccccccc", "Ari"), song("ddddddddddd", "Cy")];
        let ids: Vec<_> = super::seeds(heard.into_iter().chain(history).collect())
            .into_iter()
            .map(|t| t.video_id)
            .collect();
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
        let mixes = super::group(titles.into_iter().map(mix));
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
