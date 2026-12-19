//! Radios: the songs AutoPlay adds at the end, and "Start Radio".

use super::{Before, Move, Queue, Repeat};
use crate::{
    model::{Radio, Track},
    player::{
        station,
        timeline::{self, Entry, Source, SourceKind, Tier},
    },
};

/// How many AutoPlay songs wait after the one playing.
const AUTOPLAY_SONGS: usize = 10;
/// How many songs "Start Radio" queues.
const RADIO_SONGS: usize = 25;

/// A radio to ask for, for AutoPlay.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub seed: Track,
    playing: u64,
}

impl Queue {
    /// Whether AutoPlay should ask for a radio, and of which song. `again` asks even about
    /// a song already asked about, and falls back to earlier songs.
    pub fn wants_radio(&mut self, again: bool) -> Option<Wanted> {
        if !self.autoplay || self.repeat != Repeat::Off || self.radio_room() == 0 {
            return None;
        }
        let playing = self.entries.get(self.at)?;
        let mut seeds = self.entries[..=self.at].iter().rev();
        let tries = if again { usize::MAX } else { 1 };
        let seed = seeds
            .by_ref()
            .take(tries)
            .find(|entry| !self.exhausted.contains(&entry.track.video_id))?;
        let id = Some(seed.track.video_id.clone());
        if !again && self.asked == id {
            return None;
        }
        let wanted = Wanted {
            seed: seed.track.clone(),
            playing: playing.id,
        };
        self.asked = id;
        Some(wanted)
    }

    fn radio_room(&self) -> usize {
        let waiting = timeline::upcoming(&self.entries, self.at, Tier::Autoplay);
        AUTOPLAY_SONGS.saturating_sub(waiting.len())
    }

    /// Adds AutoPlay's songs, unless another song plays by now.
    pub fn add_autoplay(&mut self, wanted: &Wanted, radio: &Radio) {
        let room = self.radio_room();
        if self.current().map(|entry| entry.id) != Some(wanted.playing) || !self.autoplay {
            self.asked = None;
            return;
        }
        if !self.add_station(&wanted.seed, radio, room, Tier::Autoplay) {
            self.exhausted.insert(wanted.seed.video_id.clone());
        }
    }

    /// "Start Radio": this song plays on, or starts, and its radio takes the queue's place.
    /// Hand the radio to `fill_radio` when it comes.
    pub fn start_radio(&mut self, track: Track) -> Move {
        if !self.radio && !self.entries.is_empty() {
            self.before_radio = Some(Before {
                entries: self.entries.clone(),
                at: self.at,
                order: self.order.clone(),
            });
        }
        self.radio = true;
        self.order = None;
        if self.current().map(|entry| &entry.track.video_id) == Some(&track.video_id) {
            self.entries.truncate(self.at + 1);
            return Move::Stay;
        }
        let source = radio_source(&track);
        self.entries = vec![Entry::new(track, Tier::Context, Some(source))];
        self.at = 0;
        Move::Load
    }

    pub fn fill_radio(&mut self, seed: &Track, radio: &Radio) {
        let playing = self.current().map(|entry| &entry.track.video_id);
        if self.radio
            && playing == Some(&seed.video_id)
            && !self.add_station(seed, radio, RADIO_SONGS, Tier::Context)
        {
            self.stop_radio();
        }
    }

    /// Back to the queue from before the radio; the song playing plays on.
    pub fn stop_radio(&mut self) {
        self.radio = false;
        let Some(playing) = self.current().cloned() else {
            return;
        };
        let Some(Before { entries, at, order }) = self.before_radio.take() else {
            let is_radio = |entry: &Entry| {
                let source = entry.source.as_ref();
                source.is_some_and(|source| source.kind == SourceKind::Radio)
            };
            let rest = self.entries.split_off(self.at + 1);
            let rest = rest.into_iter().filter(|entry| !is_radio(entry));
            self.entries.extend(rest);
            return;
        };
        self.order = order;
        let same = |entry: &Entry| entry.track.video_id == playing.track.video_id;
        if let Some(place) = entries.iter().position(same) {
            (self.entries, self.at) = (entries, place);
        } else {
            let rest = entries.into_iter().skip(at + 1);
            self.entries = std::iter::once(playing).chain(rest).collect();
            self.at = 0;
        }
    }

    pub(super) fn leave_radio(&mut self) {
        self.radio = false;
        self.before_radio = None;
    }

    fn add_station(&mut self, seed: &Track, radio: &Radio, limit: usize, tier: Tier) -> bool {
        let queued = self.entries.iter().map(|entry| &entry.track);
        let added = station::extend(queued, &radio.candidates, limit, radio.seed_is_video, seed);
        let any = !added.is_empty();
        let source = radio_source(seed);
        let new = added
            .into_iter()
            .map(|track| Entry::new(track, tier, Some(source.clone())));
        self.entries.extend(new);
        any
    }
}

fn radio_source(seed: &Track) -> Source {
    Source {
        title: format!("{} Radio", seed.title),
        kind: SourceKind::Radio,
        id: Some(format!("RDAMVM{}", seed.video_id)),
    }
}
