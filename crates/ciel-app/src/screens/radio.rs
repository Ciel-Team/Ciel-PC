//! The Radio page: find a song to start a station, or pick one of your mixes.
//!
//! shortcut: today's recent stations, country chart stations and Replay seeds wait for
//! the radio history (phase 8) and Ciel's chart service; these come from YouTube alone.

use std::{
    collections::HashSet,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
};

use anyhow::Result;
use ciel_core::{
    model::{Item, Kind, Layout, Link, Shelf, Track},
    player::{Source, SourceKind},
    youtube::{Library, YouTube},
};
use slint::ComponentHandle;

use super::{Screen, card, list, pages, song, tell};
use crate::{Account, App, Radio as View};

#[derive(Clone)]
pub struct Radio {
    screen: Screen,
    /// Counts searches, so a slow answer never covers a newer one.
    asked: Arc<AtomicU32>,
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
        };
        let view = app.global::<View>();
        let on = radio.clone();
        view.on_search(move |words| on.search(words.trim()));
        let on = radio.clone();
        view.on_play_mix(move |id, title| on.play_mix(id.into(), title.into()));
        radio
    }

    pub fn show(&self, page: &str) {
        if page != "/radio" {
            return;
        }
        let app = self.screen.window.unwrap();
        if !app.global::<Account>().get_signed_in() {
            return;
        }
        let view = app.global::<View>();
        view.set_loading(true);
        let songs = self.screen.songs.clone();
        self.screen.ask(
            move |youtube| {
                let seeds = seeds(youtube.library(Library::Recent)?.data.tracks);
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
                view.set_seeds(list(seeds.iter().map(song)));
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

    fn play_mix(&self, id: String, title: String) {
        let player = self.screen.player.clone();
        let source = Source {
            title,
            kind: SourceKind::Radio,
            id: Some(id.clone()),
        };
        self.screen.ask(
            move |youtube| youtube.playlist(&id),
            move |app, page| match page {
                Ok(page) if !page.data.tracks.is_empty() => {
                    let tracks = page.data.tracks;
                    player.edit(move |queue, _| queue.play_list(tracks, 0, &source));
                }
                Ok(_) => tell(app, Err(anyhow::anyhow!("This mix is empty."))),
                Err(problem) => tell(app, Err(problem)),
            },
        );
    }
}

/// One song from each of the last six artists listened to, as today.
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
