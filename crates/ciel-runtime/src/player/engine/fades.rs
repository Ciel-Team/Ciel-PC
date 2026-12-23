//! From one song to the next: how long a crossfade can be and when it starts, loading the
//! next song in time, and playing them back to back with no gap when there is no fade.

use anyhow::Error;
use ciel_audio::Speaker;
use ciel_core::model::Track;
use ciel_core::player::{Move, Repeat};

use super::{EARLY, Engine, Front, Loaded, Next, SHORTEST_FADE, sleep::Sleep};

/// The next song, which the speakers will start by themselves.
pub(super) struct Armed {
    id: String,
    front: Front,
    about: String,
}

impl Engine {
    /// The sound stopped part way, usually because the connection did. The song is
    /// fetched again from there; if it still gets no further, the next one plays.
    pub(super) fn stopped(&mut self, position: f64, problem: String) {
        let Some(track) = self.queue.current().map(|e| e.track.clone()) else {
            return;
        };
        let again = fetch_again(self.cut.as_ref(), &track.video_id, position);
        (self.from, self.by_itself) = (position, true);
        if !again {
            return self.failed(&Error::msg(problem));
        }
        self.cut = Some((track.video_id.clone(), position));
        self.cancel_mix();
        self.disarm();
        self.speaker.iter().for_each(Speaker::stop);
        self.front = None;
        self.waiting_for = Some(self.loader.load(&track, position));
    }

    pub(super) fn advance(&mut self, ended: bool) {
        let fade = self.fade();
        self.by_itself = true;
        // An armed song the speakers have started: only the rest has to catch up.
        let joined = self
            .armed
            .take_if(|armed| ended && armed.front.song.position() > 0.0);
        let step = self.queue.next(ended);
        if step == Move::Stay {
            (self.playing, self.finished) = (false, true);
            self.reporter.finish();
        }
        let sleeps = ended && self.sleep_after_song();
        let current = self.queue.current().map(|e| e.track.video_id.as_str());
        match joined {
            Some(armed) if step == Move::Load && current == Some(&armed.id) => self.join_on(armed),
            joined => {
                if joined.is_some() {
                    self.speaker.iter().for_each(Speaker::stop);
                }
                self.follow(step, if ended { fade } else { 0.0 });
            }
        }
        // After following, which starts the next song.
        if sleeps {
            self.playing = false;
            self.speaker.iter().for_each(|speaker| speaker.pause(true));
        }
    }

    fn join_on(&mut self, armed: Armed) {
        self.cancel_mix();
        self.reporter.finish();
        (self.from, self.problem, self.skip_at) = (0.0, None, None);
        self.hear(armed.id, armed.about);
        self.front = Some(armed.front);
        self.queue.started();
    }

    /// With no fade, the next song is queued in the speaker to start the moment this one
    /// ends. Checked every time, so a changed queue cancels it.
    pub(super) fn arm_next(&mut self) {
        let joins = self.front.is_some()
            && !self.settings.automix
            && self.crossfade() == 0.0
            && self.sleep != Some(Sleep::AfterSong)
            && self.queue.repeat() != Repeat::One;
        let upcoming = self.queue.upcoming().filter(|_| joins);
        let Some(id) = upcoming.map(|track| track.video_id.clone()) else {
            return self.disarm();
        };
        if self.armed.as_ref().is_some_and(|armed| armed.id != id) {
            self.disarm();
        }
        let Some(speaker) = &self.speaker else { return };
        let ready = self
            .next
            .take_if(|next| next.id == id && matches!(next.loaded, Some(Ok(_))));
        if let Some(Next {
            loaded: Some(Ok(loaded)),
            ..
        }) = ready
        {
            speaker.then(Some(loaded.voice));
            let front = Front {
                song: loaded.song,
                seconds: loaded.seconds,
            };
            let about = loaded.about;
            self.armed = Some(Armed { id, front, about });
        }
    }

    /// Takes the next song back from the speakers, and keeps it ready here.
    pub(super) fn disarm(&mut self) {
        let Some(mut armed) = self.armed.take() else {
            return;
        };
        self.speaker.iter().for_each(|speaker| speaker.then(None));
        let voice = armed.front.song.seek(0.0);
        let loaded = Loaded {
            song: armed.front.song,
            voice,
            seconds: armed.front.seconds,
            about: armed.about,
        };
        self.next = Some(Next {
            ticket: 0,
            id: armed.id,
            loaded: Some(Ok(loaded)),
        });
    }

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
    /// The queue's coming song of this id, or the id alone if it has since let go of it.
    pub(super) fn queued(&self, id: &str) -> Track {
        let coming = self.queue.upcoming().filter(|track| track.video_id == id);
        coming.cloned().unwrap_or_else(|| Track {
            video_id: id.to_owned(),
            ..Track::default()
        })
    }

    pub(super) fn prepare_next(&mut self) {
        let left = self.duration() - self.position();
        if self.front.is_none() || left > EARLY + self.crossfade() {
            return;
        }
        let Some(track) = self.queue.upcoming().cloned() else {
            return;
        };
        let id = track.video_id.clone();
        if self.armed.as_ref().is_some_and(|armed| armed.id == id) {
            return;
        }
        if self.next.as_ref().is_none_or(|next| next.id != id) {
            self.next = Some(Next {
                ticket: self.loader.load(&track, 0.0),
                id,
                loaded: None,
            });
        }
    }
}

/// False when the song already stopped about here, so fetching it again won't help.
fn fetch_again(last: Option<&(String, f64)>, id: &str, position: f64) -> bool {
    last.is_none_or(|(song, at)| song != id || position > at + 5.0)
}

#[cfg(test)]
mod tests {
    use super::fetch_again;

    #[test]
    fn a_song_is_fetched_again_only_while_it_gets_further() {
        let last = ("a".to_owned(), 60.0);
        assert!(fetch_again(None, "a", 60.0));
        assert!(!fetch_again(Some(&last), "a", 61.0));
        assert!(fetch_again(Some(&last), "a", 90.0));
        assert!(fetch_again(Some(&last), "b", 10.0));
    }
}
