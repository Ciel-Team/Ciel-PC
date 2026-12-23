//! The buttons, and the answers that come back from YouTube.

use ciel_core::player::{Source, SourceKind, Wanted};

use super::{
    super::{Order, local},
    Engine,
};

impl Engine {
    pub fn obey(&mut self, order: Order) {
        match order {
            Order::Edit(edit) => {
                let position = self.position();
                let (repeat, shuffle) = (self.queue.repeat(), self.queue.is_shuffled());
                let step = edit(&mut self.queue, position);
                self.by_itself = false;
                self.follow(step, 0.0);
                // A phone's modes are its own, so they aren't saved as this computer's.
                match self.remote {
                    Some(_) => self.modes_on_phone(repeat, shuffle),
                    None => self.keep_queue_settings(),
                }
            }
            Order::Phone(phone) => self.set_phone(phone),
            Order::StartRadio(track) => {
                let step = self.queue.start_radio(track.clone());
                self.by_itself = false;
                self.follow(step, 0.0);
                let id = track.video_id.clone();
                let order = move |radio| Order::Radio(track, radio);
                self.loader.ask(move |y| y.radio(&id), order);
            }
            Order::Swap(id, version) => self.swap(&id, version),
            Order::Better(id, loaded) => self.better(&id, *loaded),
            Order::Reload => self.reload(),
            Order::PlayPause => self.play_pause(),
            Order::Playing(on) => {
                if self.playing != on {
                    self.play_pause();
                }
            }
            Order::Seek(seconds) => self.seek(seconds),
            Order::Volume(volume) if self.remote.is_some() => self.volume_on_phone(volume),
            Order::Mute if self.remote.is_some() => {
                let silent = self.remote.as_ref().is_some_and(|r| r.volume == 0.0);
                self.volume_on_phone(if silent { 1.0 } else { 0.0 });
            }
            Order::Volume(volume) => {
                (self.settings.volume, self.settings.muted) = (volume.clamp(0.0, 1.0), false);
                self.set_volume();
            }
            Order::Mute => {
                self.settings.muted = !self.settings.muted;
                self.set_volume();
            }
            Order::Crossfade(seconds) => {
                self.settings.crossfade_sec = seconds.clamp(0.0, 12.0);
                self.settings.keep(&mut self.online.store().settings);
            }
            Order::AutoMix(on) => {
                if on != self.settings.automix {
                    self.leave_mix();
                }
                self.settings.automix = on;
                self.settings.keep(&mut self.online.store().settings);
            }
            Order::AutoMixBars(bars) => {
                self.settings.automix_bars = bars;
                self.plan_again();
                self.settings.keep(&mut self.online.store().settings);
            }
            Order::Overview(show) => show(self.overview()),
            Order::Analysed => {}
            Order::Sleep(wanted) => self.set_sleep(wanted),
            Order::SleepFadeOut(on) => {
                self.settings.sleep_fade_out = on;
                self.settings.keep(&mut self.online.store().settings);
            }
            Order::SleepMinutes(minutes) => {
                // Custom goes from 5 minutes to 4 hours, 5 at a time.
                self.settings.sleep_minutes = (minutes.clamp(5, 240) + 2) / 5 * 5;
                self.settings.keep(&mut self.online.store().settings);
            }
            Order::Karaoke(on, asked_by_phone) => {
                self.leave_mix();
                self.karaoke.asked_by_phone = asked_by_phone;
                (self.karaoke.on, self.karaoke.song) = (on, None);
                self.karaoke_on_phone();
            }
            Order::KaraokeLevel(level) => {
                self.settings.karaoke_level = level.clamp(0.0, 1.0);
                self.settings.keep(&mut self.online.store().settings);
                self.karaoke_on_phone();
            }
            Order::Singable(id) => self.karaoke.singable = id,
            Order::LoopPrepared(pair, prepared) => self.loop_prepared(pair, prepared),
            Order::Lab(settings) => self.set_lab(*settings),
            Order::Exclusive(on) => self.set_exclusive(on),
            Order::ExclusiveDevice(device) => self.set_exclusive_device(device),
            Order::AccountChanged => self.reporter.finish(),
            Order::Loaded(ticket, song) => self.arrived(ticket, song),
            Order::AutoPlay(wanted, Ok(radio)) => {
                self.queue.add_autoplay(&wanted, &radio);
                if self.finished && self.queue.has_next() {
                    self.advance(true);
                }
            }
            Order::Radio(seed, Ok(radio)) => self.queue.fill_radio(&seed, &radio),
            Order::Radio(_, Err(problem)) => {
                self.queue.stop_radio();
                self.problem = Some(format!("The radio didn’t start. {problem:#}"));
            }
            Order::PlayOpened(id, play) => self.reporter.opened(&id, play),
            Order::Resume(Some(resume)) if self.queue.current().is_none() => {
                let source = resume.source.unwrap_or_else(continue_listening);
                self.queue.play_one(resume.track, &source);
                self.from = resume.position_sec;
            }
            // `look` asks for AutoPlay again after a while.
            Order::AutoPlay(_, Err(_)) | Order::Resume(_) | Order::Close => {}
        }
        self.refill();
    }

    fn refill(&mut self) {
        if self.remote.is_some() {
            return;
        }
        let wanted = self.queue.wants_radio(false);
        self.ask_radio(wanted);
    }

    pub(super) fn ask_radio(&self, wanted: Option<Wanted>) {
        let known = |wanted: &Wanted| local::is_youtube(&wanted.seed.video_id);
        if let Some(wanted) = wanted.filter(known) {
            let id = wanted.seed.video_id.clone();
            let order = move |radio| Order::AutoPlay(wanted, radio);
            self.loader.ask(move |youtube| youtube.radio(&id), order);
        }
    }

    pub(super) fn set_volume(&mut self) {
        if let Some(speaker) = &self.speaker {
            let muted = self.settings.muted;
            speaker.set_volume(if muted { 0.0 } else { self.settings.volume });
        }
        self.settings.keep(&mut self.online.store().settings);
    }

    fn keep_queue_settings(&mut self) {
        self.settings.shuffle = self.queue.is_shuffled();
        self.settings.repeat = self.queue.repeat();
        self.settings.autoplay = self.queue.has_autoplay();
        self.settings.keep(&mut self.online.store().settings);
    }
}

fn continue_listening() -> Source {
    Source {
        title: "Continue Listening".into(),
        kind: SourceKind::Other,
        id: None,
    }
}
