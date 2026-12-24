//! The play, pause and seek buttons, and what the queue decides.

use ciel_core::{model::Track, player::Move};

use super::Engine;

impl Engine {
    /// Does what the queue decided.
    pub(super) fn follow(&mut self, step: Move, fade: f64) {
        if self.remote.is_some() {
            return self.follow_on_phone(step);
        }
        match step {
            Move::Load => self.load(0.0, fade),
            Move::Restart => {
                self.reporter.finish();
                self.playing = true;
                // A restored queue's song is not loaded until something asks for it.
                if self.front.is_none() && self.waiting_for.is_none() {
                    self.load(0.0, 0.0);
                } else {
                    self.seek(0.0);
                }
            }
            Move::Stay => {}
        }
    }

    /// A Spotify song's YouTube Music one arrived, or none did. The queue holds that now.
    pub(super) fn matched(&mut self, id: &str, song: Option<Box<Track>>) {
        // A phone can't be sent the song until it is found.
        let waited =
            self.remote.is_some() && self.queue.current().is_some_and(|e| e.track.video_id == id);
        let Some(song) = song else {
            if waited {
                self.problem = Some("Not found on YouTube Music, or searches are refused".into());
            }
            return;
        };
        if let Some(next) = self.next.as_mut().filter(|next| next.id == id) {
            next.id.clone_from(&song.video_id);
        }
        self.queue.matched(id, &song);
        if waited {
            self.problem = None;
            self.follow(Move::Load, 0.0);
        }
    }

    pub(super) fn play_pause(&mut self) {
        if self.remote.is_some() {
            return self.play_on_phone(!self.playing);
        }
        self.playing = !self.playing;
        if self.skip_at.take().is_some() {
            return;
        }
        if self.playing && self.finished {
            self.finished = false;
            self.seek(0.0);
        } else if self.playing && self.front.is_none() && self.waiting_for.is_none() {
            self.failures = 0;
            self.load(self.from, 0.0);
        }
        if self.playing {
            self.retry_exclusive();
        }
        if let Some(speaker) = &self.speaker {
            speaker.pause(!self.playing);
        }
        self.save();
    }

    pub(super) fn seek(&mut self, seconds: f64) {
        if self.remote.is_some() {
            return self.seek_on_phone(seconds);
        }
        self.cancel_mix();
        self.disarm();
        let seconds = match self.duration() {
            0.0 => seconds.max(0.0),
            duration => seconds.clamp(0.0, duration),
        };
        self.from = seconds;
        self.finished = false;
        if let Some(front) = &mut self.front {
            let voice = front.song.seek(seconds);
            if let Some(speaker) = &self.speaker {
                speaker.play(voice);
                speaker.pause(!self.playing);
            }
        }
    }
}
