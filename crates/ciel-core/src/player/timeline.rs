//! The rules for ordering a queue, as plain list edits. Every song is in one of three tiers:
//! the list that was started, songs queued by hand, and the radio that plays on afterwards.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use serde::{Deserialize, Serialize};

use crate::model::Track;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Context,
    User,
    Autoplay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    Album,
    Playlist,
    Artist,
    Library,
    Search,
    Home,
    Radio,
    Queue,
    Other,
}

/// Where a song was started from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub title: String,
    #[serde(rename = "type")]
    pub kind: SourceKind,
    #[serde(default)]
    pub id: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Given once and kept while the song is in the queue.
    pub id: u64,
    pub track: Track,
    pub tier: Tier,
    pub source: Option<Source>,
}

impl Entry {
    pub fn new(track: Track, tier: Tier, source: Option<Source>) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self {
            id: NEXT.fetch_add(1, Relaxed),
            track,
            tier,
            source,
        }
    }
}

/// The places after `at` that belong to a tier.
pub fn upcoming(entries: &[Entry], at: usize, tier: Tier) -> Vec<usize> {
    let places = at + 1..entries.len();
    places.filter(|i| entries[*i].tier == tier).collect()
}

/// Starting a list keeps the songs before the picked one behind it, for Back, and the
/// songs queued by hand right after it.
pub fn start_list(kept: Vec<Entry>, tracks: Vec<Track>, at: usize, source: &Source) -> Vec<Entry> {
    let mut entries: Vec<Entry> = tracks
        .into_iter()
        .map(|track| Entry::new(track, Tier::Context, Some(source.clone())))
        .collect();
    let after = (at + 1).min(entries.len());
    entries.splice(after..after, kept);
    entries
}

/// "Play Next" goes right after the current song, "Add to Queue" after those already queued.
pub fn insertion_place(entries: &[Entry], at: usize, next: bool) -> usize {
    let start = (at + 1).min(entries.len());
    let queued = entries[start..].iter().take_while(|e| e.tier == Tier::User);
    if next { start } else { start + queued.count() }
}

/// Picks `target` from Up Next. Returns the new queue and the place to play.
/// - A song of the list, or one already played: the queue stays, unless songs queued by
///   hand were skipped; those then follow the target instead of being lost.
/// - A song queued by hand: the ones before it are dropped.
/// - A radio song becomes the new list; the old list and the radio songs skipped are dropped.
pub fn jump(entries: &[Entry], at: usize, target: usize) -> Option<(Vec<Entry>, usize)> {
    let tier = entries.get(target)?.tier;
    let after = |from: usize, tier| upcoming(entries, from, tier);
    let between = |tier| {
        let places = at + 1..target;
        let found = places.filter(|i| entries[*i].tier == tier);
        found.collect::<Vec<_>>()
    };
    let skipped_queue = between(Tier::User);
    if target <= at || (tier == Tier::Context && skipped_queue.is_empty()) {
        return Some((entries.to_vec(), target));
    }
    let mut order: Vec<usize> = (0..=at).collect();
    let mut follow = |parts: &[Vec<usize>]| order.extend(parts.concat());
    let place = match tier {
        Tier::Context => {
            let skipped = between(Tier::Context);
            let place = at + 1 + skipped.len();
            follow(&[skipped, vec![target], skipped_queue]);
            follow(&[Tier::User, Tier::Context, Tier::Autoplay].map(|tier| after(target, tier)));
            place
        }
        Tier::User => {
            follow(&[vec![target], after(target, Tier::User)]);
            follow(&[Tier::Context, Tier::Autoplay].map(|tier| after(at, tier)));
            at + 1
        }
        Tier::Autoplay => {
            follow(&[vec![target], after(at, Tier::User)]);
            follow(&[after(target, Tier::Autoplay)]);
            at + 1
        }
    };
    let mut entries: Vec<Entry> = order.into_iter().map(|i| entries[i].clone()).collect();
    if tier == Tier::Autoplay {
        entries[place].tier = Tier::Context;
    }
    Some((entries, place))
}

/// Songs queued by hand that have had their turn, once the list itself plays again.
pub fn played_by_hand(entries: &[Entry], at: usize) -> Vec<usize> {
    if entries.get(at).map(|entry| entry.tier) != Some(Tier::Context) {
        return Vec::new();
    }
    let before = 0..at;
    before.filter(|i| entries[*i].tier == Tier::User).collect()
}

/// Mixes the list and the radio, each within itself. Songs queued by hand keep their order.
pub fn shuffle(entries: Vec<Entry>) -> Vec<Entry> {
    let [queued, mut list, mut radio] = sections(entries);
    for part in [&mut list, &mut radio] {
        let before: Vec<u64> = part.iter().map(|entry| entry.id).collect();
        fastrand::shuffle(part);
        // An unchanged order would look as if the button did nothing.
        if part.iter().map(|entry| entry.id).eq(before) && !part.is_empty() {
            part.rotate_left(1);
        }
    }
    [queued, list, radio].concat()
}

/// Songs queued by hand, then the list, then the radio, each in the order given.
pub fn sections(entries: Vec<Entry>) -> [Vec<Entry>; 3] {
    let mut parts = [Vec::new(), Vec::new(), Vec::new()];
    for entry in entries {
        let part = match entry.tier {
            Tier::User => 0,
            Tier::Context => 1,
            Tier::Autoplay => 2,
        };
        parts[part].push(entry);
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "c" for the list, "u" for by hand, "a" for radio; each is named by letter and place.
    fn queue(spec: &str) -> Vec<Entry> {
        let entry = |(at, letter): (usize, char)| {
            let tier = match letter {
                'c' => Tier::Context,
                'u' => Tier::User,
                _ => Tier::Autoplay,
            };
            let video_id = format!("{letter}{at}");
            let track = Track {
                video_id,
                ..Default::default()
            };
            Entry::new(track, tier, None)
        };
        spec.chars().enumerate().map(entry).collect()
    }

    fn names(entries: &[Entry]) -> String {
        let names: Vec<&str> = entries.iter().map(|e| e.track.video_id.as_str()).collect();
        names.join(" ")
    }

    #[track_caller]
    fn jumps(spec: &str, target: usize, expected: &str, place: usize) {
        let (entries, at) = jump(&queue(spec), 0, target).unwrap();
        assert_eq!((names(&entries).as_str(), at), (expected, place));
    }

    #[test]
    fn a_new_list_keeps_the_songs_queued_by_hand() {
        let kept = queue("uu");
        let source = Source {
            title: "Album".into(),
            kind: SourceKind::Album,
            id: None,
        };
        let tracks = queue("ccc").into_iter().map(|entry| entry.track).collect();
        assert_eq!(
            names(&start_list(kept, tracks, 1, &source)),
            "c0 c1 u0 u1 c2"
        );
    }

    #[test]
    fn queues_next_and_last() {
        let entries = queue("cuucc");
        assert_eq!(insertion_place(&entries, 0, true), 1);
        assert_eq!(insertion_place(&entries, 0, false), 3);
        assert_eq!(insertion_place(&[], 0, false), 0);
    }

    #[test]
    fn jumping_follows_the_rules_of_each_tier() {
        jumps("ccc", 2, "c0 c1 c2", 2);
        jumps("cucccu", 3, "c0 c2 c3 u1 u5 c4", 2);
        jumps("cuuucca", 3, "c0 u3 c4 c5 a6", 1);
        jumps("ccuaaa", 4, "c0 a4 u2 a5", 1);
        assert!(jump(&queue("cc"), 0, 2).is_none());
    }

    #[test]
    fn a_picked_radio_song_becomes_the_list() {
        let (entries, at) = jump(&queue("caa"), 0, 1).unwrap();
        assert_eq!(entries[at].tier, Tier::Context);
    }

    #[test]
    fn songs_queued_by_hand_leave_once_the_list_plays_again() {
        assert_eq!(played_by_hand(&queue("cuc"), 2), [1]);
        assert!(played_by_hand(&queue("cuc"), 1).is_empty());
    }

    #[test]
    fn shuffling_always_changes_something_but_never_what_was_queued_by_hand() {
        for _ in 0..50 {
            let entries = queue("cuacuac");
            let mixed = names(&shuffle(entries.clone()));
            assert!(mixed.starts_with("u1 u4 c"), "{mixed}");
            assert!(mixed.ends_with("a5 a2"), "{mixed}");
            assert!(!mixed.contains("c0 c3 c6"), "{mixed}");
        }
    }
}
