//! What the player writes down and what it tells the window.

use std::time::Instant;

use ciel_core::player::Resume;

use super::{
    super::{Now, Shown},
    Engine,
};

impl Engine {
    pub(super) fn save(&mut self) {
        self.saved = Instant::now();
        let current = self.queue.current().filter(|_| self.front.is_some());
        let resume = current.map(|entry| Resume {
            account_id: Some(self.online.account()),
            track: entry.track.clone(),
            position_sec: self.position(),
            duration_sec: self.duration(),
            source: entry.source.clone(),
            ..Default::default()
        });
        let mut store = self.online.store();
        if let Some(resume) = resume {
            resume.write(&mut store.playback);
        }
        if let Err(problem) = store.playback.save().and_then(|()| store.settings.save()) {
            eprintln!("saving: {problem:#}");
        }
    }

    /// Tells the window, only when something changed.
    pub(super) fn tell(&mut self) {
        let now = Now {
            track: self.queue.current().map(|entry| entry.track.clone()),
            playing: self.playing,
            loading: self.waiting_for.is_some()
                || self.remote.as_ref().is_some_and(|r| r.buffering)
                || (self.playing && self.front.as_ref().is_some_and(|f| f.song.waiting())),
            switching: self.swap.is_some(),
            position: self.position() as u32,
            duration: self.duration() as u32,
            volume: self
                .remote
                .as_ref()
                .map_or(self.settings.volume, |r| r.volume),
            muted: self.remote.is_none() && self.settings.muted,
            shuffle: self.queue.is_shuffled(),
            repeat: self.queue.repeat(),
            autoplay: self.queue.has_autoplay(),
            crossfade: self.settings.crossfade_sec,
            automix: self.settings.automix,
            automix_bars: self.settings.automix_bars,
            mix_window: self.automix.window,
            mixing: self.automix.mixing(),
            mix_style: self.automix.describe(),
            karaoke: self.karaoke.on,
            sleep_left: self.sleep_left(),
            sleep_after_song: self.sleep == Some(super::sleep::Sleep::AfterSong),
            sleep_fade_out: self.settings.sleep_fade_out,
            sleep_minutes: self.settings.sleep_minutes,
            karaoke_level: self.settings.karaoke_level,
            karaoke_status: self.karaoke.status,
            radio: self.queue.is_radio(),
            problem: self.problem.clone(),
            stream: self
                .queue
                .current()
                .and_then(|entry| self.heard.get(&entry.track.video_id).cloned())
                .unwrap_or_default(),
        };
        if now != self.shown {
            (self.show)(Shown::Now(Box::new(now.clone())));
            self.shown = now;
        }
        let ids = self.queue.entries().iter().map(|entry| entry.id).collect();
        let queue = (ids, self.queue.at());
        if queue != self.shown_queue {
            let entries = self.queue.entries().to_vec();
            (self.show)(Shown::Queue(entries, self.queue.at()));
            self.shown_queue = queue;
        }
    }
}
