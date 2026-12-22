//! From one song to the next: how long a crossfade can be and when it starts, fetching the
//! next song in time, and joining it on with no gap when there is no fade.

use ciel_audio::Speaker;
use ciel_core::player::{Move, Repeat};

use super::{EARLY, Engine, Front, Loaded, Next, SHORTEST_FADE, sleep::Sleep};

/// The next song, which the speakers will start by themselves.
pub(super) struct Armed {
    id: String,
    front: Front,
    about: String,
}

impl Engine {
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

    /// With no fade between them, the next song is handed to the speakers to start the moment
    /// this one runs out. Looked at again each time, so a changed queue takes it back.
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
    pub(super) fn prepare_next(&mut self) {
        let left = self.duration() - self.position();
        if self.front.is_none() || left > EARLY + self.crossfade() {
            return;
        }
        let Some(id) = self.queue.upcoming().map(|track| track.video_id.clone()) else {
            return;
        };
        if self.armed.as_ref().is_some_and(|armed| armed.id == id) {
            return;
        }
        if self.next.as_ref().is_none_or(|next| next.id != id) {
            self.next = Some(Next {
                ticket: self.loader.load(&id, 0.0),
                id,
                loaded: None,
            });
        }
    }
}
