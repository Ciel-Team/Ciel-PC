//! Listen Together: the queue as the party has it, each song queued by hand or by AutoPlay.

use super::{Move, Queue};
use crate::{
    model::Track,
    player::timeline::{Entry, Tier},
};

impl Queue {
    /// The party's queue, playing the song at `at`.
    pub fn set_party(&mut self, tracks: Vec<(Track, Tier)>, at: usize) -> Move {
        if tracks.is_empty() {
            return Move::Stay;
        }
        self.leave_radio();
        self.order = None;
        self.at = at.min(tracks.len() - 1);
        self.entries = tracks
            .into_iter()
            .map(|(track, tier)| Entry::new(track, tier, None))
            .collect();
        Move::Load
    }

    /// What comes after the song playing, as the party has it.
    pub fn set_upcoming(&mut self, tracks: Vec<(Track, Tier)>) -> Move {
        self.entries.truncate(self.at + 1);
        self.entries.extend(
            tracks
                .into_iter()
                .map(|(track, tier)| Entry::new(track, tier, None)),
        );
        Move::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Track;

    fn track(id: &str) -> Track {
        Track {
            video_id: id.into(),
            ..Track::default()
        }
    }

    #[test]
    fn the_party_queue_takes_the_place_of_ours() {
        let mut queue = Queue::new(true, Default::default(), true);
        let tracks = ["a", "b", "c"].map(|id| (track(id), Tier::User)).to_vec();
        assert_eq!(queue.set_party(tracks, 1), Move::Load);
        assert_eq!(queue.current().unwrap().track.video_id, "b");
        assert_eq!(
            queue.set_upcoming(vec![(track("d"), Tier::Autoplay)]),
            Move::Stay
        );
        let ids: Vec<_> = queue
            .entries()
            .iter()
            .map(|entry| entry.track.video_id.as_str())
            .collect();
        assert_eq!(ids, ["a", "b", "d"]);
        assert_eq!(queue.entries()[2].tier, Tier::Autoplay);
    }
}
