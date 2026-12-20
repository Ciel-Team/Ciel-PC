//! Crossfades: how long one can be, when it starts, and fetching the next song in time.

use ciel_core::player::Repeat;

use super::{EARLY, Engine, Next, SHORTEST_FADE};

impl Engine {
    /// How long a fade into the next song can be right now; 0 when there can't be one.
    pub(super) fn fade(&self) -> f64 {
        let left = self.duration() - self.position();
        let fits = self.front.is_some() && left >= SHORTEST_FADE;
        if fits {
            self.crossfade().min(left)
        } else {
            0.0
        }
    }

    pub(super) fn can_fade(&self) -> bool {
        let crossfade = self.crossfade();
        let ready = self
            .next
            .as_ref()
            .is_some_and(|next| matches!(next.loaded, Some(Ok(_))));
        ready
            && crossfade > 0.0
            && self.queue.repeat() != Repeat::One
            && self.fade() > 0.0
            && self.duration() - self.position() <= crossfade
    }

    /// Fetches the next song shortly before its turn.
    pub(super) fn prepare_next(&mut self) {
        let left = self.duration() - self.position();
        if self.front.is_none() || left > EARLY + self.crossfade() {
            return;
        }
        let Some(id) = self.queue.upcoming().map(|track| track.video_id.clone()) else {
            return;
        };
        if self.next.as_ref().is_none_or(|next| next.id != id) {
            self.next = Some(Next {
                ticket: self.loader.load(&id, 0.0),
                id,
                loaded: None,
            });
        }
    }
}
