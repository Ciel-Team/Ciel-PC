//! The queue: what plays now, what comes next, and what the buttons do to it.

mod party;
mod radio;

use std::collections::{HashMap, HashSet};

pub use radio::Wanted;
use serde::{Deserialize, Serialize};

use super::timeline::{self, Entry, Source, Tier};
use crate::model::Track;

/// Later than this in a song, Back starts it again instead of going to the one before.
const BACK_RESTARTS_AFTER: f64 = 10.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

/// What to do after a button, or at the end of a song.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// Load the song at `Queue::at` and play it.
    Load,
    /// Start the song that is already playing again.
    Restart,
    /// There is nothing to go to.
    Stay,
}

struct Before {
    entries: Vec<Entry>,
    at: usize,
    order: Option<HashMap<u64, usize>>,
}

#[derive(Default)]
pub struct Queue {
    entries: Vec<Entry>,
    at: usize,
    shuffle: bool,
    repeat: Repeat,
    autoplay: bool,
    /// Where each song stood before shuffle.
    order: Option<HashMap<u64, usize>>,
    /// The queue a radio took the place of.
    before_radio: Option<Before>,
    radio: bool,
    /// The last song AutoPlay asked about, and those whose radio had nothing new.
    asked: Option<String>,
    exhausted: HashSet<String>,
}

impl Queue {
    pub fn new(shuffle: bool, repeat: Repeat, autoplay: bool) -> Self {
        Self {
            shuffle,
            repeat,
            autoplay,
            ..Default::default()
        }
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn at(&self) -> usize {
        self.at
    }

    pub fn current(&self) -> Option<&Entry> {
        self.entries.get(self.at)
    }

    pub fn is_shuffled(&self) -> bool {
        self.shuffle
    }

    pub fn repeat(&self) -> Repeat {
        self.repeat
    }

    pub fn has_autoplay(&self) -> bool {
        self.autoplay
    }

    pub fn is_radio(&self) -> bool {
        self.radio
    }

    fn queued_by_hand(&self) -> Vec<Entry> {
        let places = timeline::upcoming(&self.entries, self.at, Tier::User);
        places.iter().map(|i| self.entries[*i].clone()).collect()
    }

    /// Shows another device's queue as it is, at its playing song. Nothing is loaded.
    pub fn mirror(&mut self, tracks: Vec<Track>, at: usize, source: &Source) {
        (self.order, self.before_radio, self.radio) = (None, None, false);
        self.at = at.min(tracks.len().saturating_sub(1));
        self.entries = tracks
            .into_iter()
            .map(|track| Entry::new(track, Tier::Context, Some(source.clone())))
            .collect();
    }

    /// Repeat and shuffle as told, leaving the order alone.
    pub fn set_flags(&mut self, repeat: Repeat, shuffle: bool) {
        (self.repeat, self.shuffle) = (repeat, shuffle);
    }

    /// Starts an album, a playlist or any other list at one of its songs.
    pub fn play_list(&mut self, tracks: Vec<Track>, at: usize, source: &Source) -> Move {
        if tracks.is_empty() {
            return Move::Stay;
        }
        self.leave_radio();
        let at = at.min(tracks.len() - 1);
        let mut entries = timeline::start_list(self.queued_by_hand(), tracks, at, source);
        if self.shuffle {
            self.order = Some(places(&entries));
            let picked = entries.remove(at);
            entries = [vec![picked], timeline::shuffle(entries)].concat();
        } else {
            self.order = None;
        }
        self.at = if self.shuffle { 0 } else { at };
        self.entries = entries;
        Move::Load
    }

    /// A header's Shuffle button: shuffle on, starting from a song picked at random.
    pub fn shuffle_list(&mut self, tracks: Vec<Track>, source: &Source) -> Move {
        self.shuffle = true;
        let at = fastrand::usize(..tracks.len().max(1));
        self.play_list(tracks, at, source)
    }

    /// Plays one song on its own.
    pub fn play_one(&mut self, track: Track, source: &Source) -> Move {
        self.leave_radio();
        self.order = None;
        self.entries = timeline::start_list(self.queued_by_hand(), vec![track], 0, source);
        self.at = 0;
        Move::Load
    }

    /// "Play Next" when `next`, else "Add to Queue".
    pub fn add(&mut self, tracks: Vec<Track>, source: Option<&Source>, next: bool) -> Move {
        let was_empty = self.entries.is_empty();
        let place = timeline::insertion_place(&self.entries, self.at, next);
        let place = if was_empty { 0 } else { place };
        let new = tracks
            .into_iter()
            .map(|track| Entry::new(track, Tier::User, source.cloned()));
        self.entries.splice(place..place, new);
        if was_empty && !self.entries.is_empty() {
            Move::Load
        } else {
            Move::Stay
        }
    }

    /// Adds a station's next song, before AutoPlay's own. Says no once something else plays.
    pub fn follow(&mut self, track: Track, source: &Source) -> bool {
        let playing = self.current().and_then(|entry| entry.source.as_ref());
        if playing != Some(source) {
            return false;
        }
        let known = |entry: &Entry| entry.track.video_id == track.video_id;
        if !self.entries.iter().any(known) {
            let rest = timeline::upcoming(&self.entries, self.at, Tier::Autoplay);
            let place = rest.first().copied().unwrap_or(self.entries.len());
            let entry = Entry::new(track, Tier::Context, Some(source.clone()));
            self.entries.insert(place, entry);
        }
        true
    }

    /// The song playing becomes its other version, in the same place.
    pub fn replace(&mut self, track: Track) {
        if let Some(entry) = self.entries.get_mut(self.at) {
            entry.track = track;
        }
    }

    /// Every entry with this id becomes `song`: a Spotify one, once found on YouTube Music.
    pub fn matched(&mut self, id: &str, song: &Track) {
        for entry in self.entries.iter_mut().filter(|e| e.track.video_id == id) {
            entry.track = song.clone();
        }
    }

    pub fn jump(&mut self, target: usize) -> Move {
        if target == self.at {
            return Move::Stay;
        }
        let Some(jumped) = timeline::jump(&self.entries, self.at, target) else {
            return Move::Stay;
        };
        (self.entries, self.at) = jumped;
        Move::Load
    }

    pub fn remove(&mut self, place: usize) {
        if place != self.at && place < self.entries.len() {
            self.entries.remove(place);
            self.at -= usize::from(place < self.at);
        }
    }

    /// Only what is still to come can be moved.
    pub fn reorder(&mut self, from: usize, to: usize) {
        let upcoming = self.at + 1..self.entries.len();
        if upcoming.contains(&from) && upcoming.contains(&to) {
            let entry = self.entries.remove(from);
            self.entries.insert(to, entry);
        }
    }

    /// Takes out the songs queued by hand. The list and AutoPlay stay.
    pub fn clear(&mut self) {
        let at = self.at;
        let mut place = 0;
        self.entries.retain(|entry| {
            let keep = place <= at || entry.tier != Tier::User;
            place += 1;
            keep
        });
    }

    pub fn toggle_shuffle(&mut self) {
        self.shuffle = !self.shuffle;
        if self.entries.is_empty() {
            return;
        }
        let mut upcoming = self.entries.split_off(self.at + 1);
        if self.shuffle {
            let mut before = places(&self.entries);
            let start = before.len();
            before.extend(upcoming.iter().zip(start..).map(|(e, place)| (e.id, place)));
            self.order = Some(before);
            upcoming = timeline::shuffle(upcoming);
        } else {
            let order = self.order.take().unwrap_or_default();
            // Songs added since keep their place at the end.
            upcoming.sort_by_key(|entry| order.get(&entry.id).copied().unwrap_or(usize::MAX));
            upcoming = timeline::sections(upcoming).concat();
        }
        self.entries.extend(upcoming);
    }

    pub fn set_repeat(&mut self, repeat: Repeat) {
        self.repeat = repeat;
        self.asked = None;
    }

    pub fn set_autoplay(&mut self, autoplay: bool) {
        self.autoplay = autoplay;
        self.asked = None;
        if !autoplay {
            let (at, mut place) = (self.at, 0);
            self.entries.retain(|entry| {
                let keep = place <= at || entry.tier != Tier::Autoplay;
                place += 1;
                keep
            });
        }
    }

    /// The song after this one if nobody touches anything, for getting it ready.
    pub fn upcoming(&self) -> Option<&Track> {
        if self.repeat == Repeat::One {
            return None;
        }
        let (kept, at) = self.after(false)?;
        Some(&self.entries[kept[at]].track)
    }

    /// The places that stay in the queue, and which of those is next.
    fn after(&self, ended: bool) -> Option<(Vec<usize>, usize)> {
        let all = 0..self.entries.len();
        if self.at + 1 < self.entries.len() {
            return Some((all.collect(), self.at + 1));
        }
        if self.repeat == Repeat::Off || (ended && self.repeat == Repeat::One) {
            return None;
        }
        // Round again, without the songs queued by hand: they have had their turn.
        let kept: Vec<usize> = all
            .filter(|i| self.entries[*i].tier != Tier::User)
            .collect();
        (!kept.is_empty()).then_some((kept, 0))
    }

    /// On to the next song: by the button, or because this one `ended`.
    pub fn next(&mut self, ended: bool) -> Move {
        if ended && self.repeat == Repeat::One {
            return Move::Restart;
        }
        let Some((kept, at)) = self.after(ended) else {
            return Move::Stay;
        };
        self.entries = kept.iter().map(|i| self.entries[*i].clone()).collect();
        self.at = at;
        Move::Load
    }

    pub fn back(&mut self, seconds: f64) -> Move {
        if seconds > BACK_RESTARTS_AFTER {
            return Move::Restart;
        }
        if self.at > 0 {
            self.at -= 1;
        } else if self.repeat == Repeat::All && self.entries.len() > 1 {
            self.at = self.entries.len() - 1;
        } else {
            return Move::Restart;
        }
        Move::Load
    }

    /// Call once a song is under way. Songs queued by hand leave when the list plays again.
    pub fn started(&mut self) {
        let played = timeline::played_by_hand(&self.entries, self.at);
        for place in played.into_iter().rev() {
            self.entries.remove(place);
            self.at -= 1;
        }
    }

    pub fn has_next(&self) -> bool {
        self.at + 1 < self.entries.len()
    }
}

fn places(entries: &[Entry]) -> HashMap<u64, usize> {
    let ids = entries.iter().map(|entry| entry.id);
    ids.zip(0..).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::timeline::SourceKind;

    #[test]
    fn a_found_spotify_song_takes_its_place_wherever_it_is() {
        let song = |id: &str| Track {
            video_id: id.into(),
            ..Track::default()
        };
        let source = Source {
            title: "Liked Songs".into(),
            kind: SourceKind::Playlist,
            id: None,
        };
        let mut queue = Queue::new(false, Repeat::Off, false);
        let listed = vec![song("spotify:a"), song("b"), song("spotify:a")];
        queue.play_list(listed, 0, &source);
        queue.matched("spotify:a", &song("yt"));
        let ids: Vec<&str> = queue
            .entries()
            .iter()
            .map(|e| e.track.video_id.as_str())
            .collect();
        assert_eq!(ids, ["yt", "b", "yt"]);
    }
}
