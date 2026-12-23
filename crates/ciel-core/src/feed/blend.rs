//! Add-on results among YouTube's, mixed as the Android app mixes them.

use std::collections::{HashMap, HashSet};

use crate::{
    matching::{Title, shares_artist},
    model::{Item, Shelf, Track},
};

/// One add-on shelf follows this many of YouTube's.
const EVERY: usize = 2;
/// An add-on shelf with fewer new songs than this is left out.
const FEWEST: usize = 4;
/// How many seconds two lengths of one recording may differ.
const SLACK: f64 = 3.0;
/// What add-ons are asked for before anything is known about someone's taste.
pub const STARTERS: [&str; 2] = ["Top hits", "New music"];

/// The recordings a feed has shown, so each appears once however it is credited.
#[derive(Default)]
pub struct Seen {
    ids: HashSet<String>,
    titles: HashMap<String, Vec<(String, Option<f64>)>>,
}

impl Seen {
    /// True, and remembered, when this is not a recording already shown.
    pub fn add(&mut self, id: &str, title: &str, artist: &str, seconds: Option<f64>) -> bool {
        if !self.ids.insert(id.to_owned()) {
            return false;
        }
        let read = Title::read(title, artist);
        if read.core.is_empty() {
            return true;
        }
        let takes: Vec<&str> = read.takes.iter().map(String::as_str).collect();
        let key = format!("{}|{}", read.core, takes.join(","));
        let same = self.titles.entry(key).or_default();
        let shown = same.iter().any(|(other, length)| {
            shares_artist(other, artist)
                && seconds
                    .zip(*length)
                    .is_none_or(|(a, b)| (a - b).abs() <= SLACK)
        });
        if !shown {
            same.push((artist.to_owned(), seconds));
        }
        !shown
    }

    /// Cards that aren't songs always pass.
    fn card(&mut self, item: &Item) -> bool {
        item.track().is_none() || self.add(&item.id, &item.title, &artist(item), None)
    }
}

/// YouTube words the second line "Song • Artist • 3:05" where it links no artist.
fn artist(item: &Item) -> String {
    if !item.artists.is_empty() {
        let names: Vec<&str> = item.artists.iter().map(|a| a.name.as_str()).collect();
        return names.join(", ");
    }
    let mut parts = item.subtitle.split('•').map(str::trim);
    let first = parts.next().unwrap_or_default();
    let named = match first {
        "Song" | "Video" => parts.next().unwrap_or_default(),
        _ => first,
    };
    named.to_owned()
}

/// Puts the add-on shelves among YouTube's, whose copy of a song wins.
pub fn merge(youtube: Vec<Shelf>, extras: Vec<Shelf>) -> Vec<Shelf> {
    let mut seen = Seen::default();
    for item in youtube.iter().flat_map(|shelf| &shelf.items) {
        seen.card(item);
    }
    let kept: Vec<Shelf> = extras
        .into_iter()
        .filter_map(|mut shelf| {
            shelf.items.retain(|item| seen.card(item));
            (shelf.items.len() >= FEWEST).then_some(shelf)
        })
        .collect();
    let mut kept = kept.into_iter();
    let mut merged = Vec::new();
    for (place, shelf) in youtube.into_iter().enumerate() {
        merged.push(shelf);
        if place % EVERY == EVERY - 1 {
            merged.extend(kept.next());
        }
    }
    merged.extend(kept);
    merged
}

/// One song from each add-on in turn, each recording once.
pub fn interleave(sources: Vec<Vec<Track>>) -> Vec<Track> {
    let longest = sources.iter().map(Vec::len).max().unwrap_or(0);
    let mut sources: Vec<_> = sources.into_iter().map(Vec::into_iter).collect();
    let mut seen = Seen::default();
    let mut mixed = Vec::new();
    for _ in 0..longest {
        for song in sources.iter_mut().filter_map(Iterator::next) {
            let artist = song.artist_line();
            if seen.add(&song.video_id, &song.title, &artist, song.duration_sec) {
                mixed.push(song);
            }
        }
    }
    mixed
}

/// Takes turns between the lists (picked, most played, recommended), each name once.
pub fn taste_artists(lists: &[Vec<String>]) -> Vec<String> {
    let longest = lists.iter().map(Vec::len).max().unwrap_or(0);
    let mut seen = HashSet::new();
    let turns: Vec<String> = (0..longest)
        .flat_map(|place| lists.iter().filter_map(move |list| list.get(place)))
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty() && seen.insert(name.to_lowercase()))
        .collect();
    match turns.is_empty() {
        true => STARTERS.map(str::to_owned).to_vec(),
        false => turns,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Layout;

    fn shelf(title: &str, items: Vec<Item>) -> Shelf {
        Shelf {
            title: title.into(),
            strapline: None,
            layout: Layout::Square,
            items,
            see_all: None,
        }
    }

    fn song(id: &str, title: &str, artist: &str) -> Item {
        Item::song(&Track::named(id, title, artist))
    }

    fn four(prefix: &str) -> Vec<Item> {
        let names = ["Alpha", "Bravo", "Charlie", "Delta"];
        let one = |name: &&str| song(&format!("{prefix}{name}"), &format!("{prefix} {name}"), "A");
        names.iter().map(one).collect()
    }

    #[test]
    fn an_addon_shelf_follows_every_two_and_the_rest_end_the_feed() {
        let youtube = ["one", "two", "three"].map(|t| shelf(t, four(t))).to_vec();
        let extras = ["x", "y"].map(|t| shelf(t, four(t))).to_vec();
        let merged = merge(youtube, extras);
        let titles: Vec<&str> = merged.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["one", "two", "x", "three", "y"]);
    }

    #[test]
    fn youtubes_copy_wins_and_a_shelf_left_short_is_dropped() {
        let youtube = vec![shelf("yt", vec![song("v1", "Halo", "Beyoncé")])];
        let mut items = four("x");
        items[0] = song("src:a::1", "Halo (Official Video)", "Beyoncé");
        assert_eq!(merge(youtube, vec![shelf("x", items)]).len(), 1);
    }

    #[test]
    fn sources_take_turns_and_one_recording_stays_once() {
        let first = vec![
            Track::named("a1", "Sun", "Band"),
            Track::named("a2", "Moon", "Band"),
        ];
        let second = vec![
            Track::named("b1", "Sun", "Band"),
            Track::named("b2", "Star", "Band"),
        ];
        let mixed = interleave(vec![first, second]);
        let ids: Vec<&str> = mixed.iter().map(|t| t.video_id.as_str()).collect();
        assert_eq!(ids, ["a1", "a2", "b2"]);
    }

    #[test]
    fn taste_takes_turns_and_has_a_start() {
        let lists = [
            vec!["Sade".into(), "Muse".into()],
            vec!["sade".into(), "Air".into()],
        ];
        assert_eq!(taste_artists(&lists), ["Sade", "Muse", "Air"]);
        assert_eq!(taste_artists(&[]), STARTERS);
    }
}
