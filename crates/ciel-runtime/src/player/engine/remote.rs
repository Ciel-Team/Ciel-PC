//! While a phone is the one playing, this computer is its remote: the player shows the
//! phone's song, and its buttons are sent there instead of playing anything here.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use ciel_audio::Speaker;
use ciel_core::{
    connect::protocol::{ConnectTrack, Control, Load, State, queue_window},
    model::Track,
    player::{Move, Repeat, Source},
    spotify,
};

use super::Engine;

/// How long after a button the phone's older reports are ignored.
const SETTLING: Duration = Duration::from_millis(1500);

/// The phone this computer is the remote of.
pub trait Phone: Send + Sync {
    /// Where its songs are said to come from.
    fn source(&self) -> Source;
    /// What it last said it was doing, and how long ago.
    fn heard(&self) -> Option<(State, Duration)>;
    /// Its queue, and the playing song's place in it.
    fn queue(&self) -> Option<(Vec<ConnectTrack>, i64)>;
    fn control(&self, control: Control);
    fn load(&self, load: Load);
}

pub(super) struct Remote {
    phone: Arc<dyn Phone>,
    /// The queue as the phone knows it, to tell a move within it from a new one.
    ids: Vec<String>,
    asked: Instant,
    looked: Instant,
    pub(super) volume: f64,
    pub(super) buffering: bool,
}

impl Remote {
    fn send(&mut self, control: Control) {
        self.asked = Instant::now();
        self.phone.control(control);
    }
}

fn seek_to(seconds: f64) -> Control {
    Control {
        position_ms: Some((seconds.max(0.0) * 1000.0) as u64),
        ..Control::new("seek")
    }
}

fn repeat_name(repeat: Repeat) -> &'static str {
    match repeat {
        Repeat::Off => "off",
        Repeat::All => "all",
        Repeat::One => "one",
    }
}

fn repeat_named(name: &str) -> Repeat {
    match name {
        "all" => Repeat::All,
        "one" => Repeat::One,
        _ => Repeat::Off,
    }
}

impl Engine {
    fn queue_ids(&self) -> Vec<String> {
        let entries = self.queue.entries().iter();
        entries.map(|e| e.track.video_id.clone()).collect()
    }

    pub(super) fn set_phone(&mut self, phone: Option<Arc<dyn Phone>>) {
        let Some(phone) = phone else {
            if self.remote.take().is_some() {
                self.playing = false;
                self.queue
                    .set_flags(self.settings.repeat, self.settings.shuffle);
            }
            return;
        };
        self.from = self.position();
        self.cancel_mix();
        self.disarm();
        self.reporter.finish();
        self.speaker.iter().for_each(Speaker::stop);
        (self.front, self.next, self.waiting_for, self.swap) = (None, None, None, None);
        (self.problem, self.skip_at, self.finished) = (None, None, false);
        self.remote = Some(Remote {
            phone,
            ids: self.queue_ids(),
            asked: Instant::now(),
            looked: Instant::now(),
            volume: self.settings.volume,
            buffering: false,
        });
    }

    /// The queue decided something: the phone is told instead.
    pub(super) fn follow_on_phone(&mut self, step: Move) {
        // A Spotify song has to be found before the phone can be sent it.
        if step == Move::Load
            && let Some(entry) = self.queue.current()
            && entry.track.video_id.starts_with(spotify::MARK)
        {
            self.loader.match_spotify(&entry.track);
            self.problem = Some("Looking for this on YouTube Music…".into());
            return;
        }
        let ids = self.queue_ids();
        let Some(remote) = &mut self.remote else {
            return;
        };
        match step {
            Move::Stay => return,
            Move::Restart => remote.send(seek_to(0.0)),
            Move::Load if ids == remote.ids => {
                // The same queue: only the place in it moves.
                remote.send(Control {
                    id: ids.get(self.queue.at()).cloned(),
                    ..Control::new("jump")
                });
            }
            Move::Load => {
                let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
                let (positions, index) = queue_window(&refs, self.queue.at());
                if index < 0 {
                    self.problem = Some("This song can’t play on the phone".into());
                    return;
                }
                let entries = self.queue.entries();
                remote.asked = Instant::now();
                remote.phone.load(Load {
                    tracks: positions
                        .iter()
                        .map(|&i| ConnectTrack::from(&entries[i].track))
                        .collect(),
                    index,
                    position_ms: 0,
                    playing: true,
                    repeat: Some(repeat_name(self.queue.repeat()).into()),
                    shuffle: None,
                });
                remote.ids = ids;
            }
        }
        (self.playing, self.from) = (true, 0.0);
    }

    pub(super) fn play_on_phone(&mut self, play: bool) {
        if let Some(remote) = &mut self.remote {
            self.playing = play;
            remote.send(Control::new(if play { "play" } else { "pause" }));
        }
    }

    pub(super) fn seek_on_phone(&mut self, seconds: f64) {
        if let Some(remote) = &mut self.remote {
            self.from = seconds.max(0.0);
            remote.send(seek_to(seconds));
        }
    }

    pub(super) fn volume_on_phone(&mut self, volume: f64) {
        if let Some(remote) = &mut self.remote {
            remote.volume = volume.clamp(0.0, 1.0);
            remote.send(Control {
                volume: Some(remote.volume),
                ..Control::new("volume")
            });
        }
    }

    pub(super) fn karaoke_on_phone(&mut self) {
        let (on, level) = (self.karaoke.on, self.settings.karaoke_level);
        if let Some(remote) = &mut self.remote {
            remote.send(Control {
                karaoke: Some(on),
                karaoke_level: Some(level),
                ..Control::new("karaoke")
            });
        }
    }

    /// After a queue button: whatever it changed about repeat and shuffle.
    pub(super) fn modes_on_phone(&mut self, repeat: Repeat, shuffle: bool) {
        let (new_repeat, new_shuffle) = (self.queue.repeat(), self.queue.is_shuffled());
        let Some(remote) = &mut self.remote else {
            return;
        };
        if new_repeat != repeat {
            remote.send(Control {
                repeat: Some(repeat_name(new_repeat).into()),
                ..Control::new("repeat")
            });
        }
        if new_shuffle != shuffle {
            remote.send(Control {
                shuffle: Some(new_shuffle),
                ..Control::new("shuffle")
            });
        }
    }

    /// Each look while the phone plays: its song, queue and place become what is shown.
    pub(super) fn look_at_phone(&mut self) {
        self.sleep_ahead();
        let Some(remote) = &mut self.remote else {
            return;
        };
        let settled = remote.asked.elapsed() >= SETTLING;
        let mut pause = false;
        if !settled && self.playing && !remote.buffering {
            self.from += remote.looked.elapsed().as_secs_f64();
        }
        remote.looked = Instant::now();
        if let Some((state, age)) = remote.phone.heard().filter(|_| settled) {
            let (tracks, index) = remote.phone.queue().unwrap_or_default();
            let ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
            // The state can be a moment ahead of the queue.
            let playing = state.track.as_ref().map(|t| &t.id);
            let listed = index.max(0) as usize;
            let at = playing.and_then(|id| match ids.get(listed) == Some(id) {
                true => Some(listed),
                false => ids.iter().position(|one| one == id),
            });
            let source = remote.phone.source();
            let before = self.queue.current().map(|e| e.track.video_id.clone());
            if let Some(at) = at {
                if ids != remote.ids || at != self.queue.at() {
                    let tracks = tracks.iter().map(Track::from).collect();
                    self.queue.mirror(tracks, at, &source);
                    remote.ids = ids;
                }
            } else if let Some(track) = state.track.as_ref()
                && before.as_ref() != Some(&track.id)
            {
                self.queue.mirror(vec![Track::from(track)], 0, &source);
                remote.ids = vec![track.id.clone()];
            }
            self.queue
                .set_flags(repeat_named(&state.repeat), state.shuffle);
            if let Some(entry) = self.queue.current()
                && entry.track.duration_sec.is_none()
                && state.duration_ms > 0
            {
                let mut track = entry.track.clone();
                track.duration_sec = Some(state.duration_ms as f64 / 1000.0);
                self.queue.replace(track);
            }
            let ran = match state.playing && !state.buffering {
                true => age.as_secs_f64(),
                false => 0.0,
            };
            self.from = state.position_ms as f64 / 1000.0 + ran;
            (self.playing, remote.buffering, remote.volume) =
                (state.playing, state.buffering, state.volume);
            self.karaoke.on = state.karaoke.unwrap_or(self.karaoke.on);
            if let Some(level) = state.karaoke_level {
                self.settings.karaoke_level = level;
            }
            let after = self.queue.current().map(|e| &e.track.video_id);
            let changed = before.is_some() && before.as_ref() != after;
            // "After this song" on the sleep timer pauses the phone as the song changes.
            pause = changed && self.sleep_after_song();
        }
        if pause {
            self.play_on_phone(false);
        }
        if let Some(entry) = self.queue.current() {
            self.clock
                .set(&entry.track.video_id, self.from, self.playing);
        }
        self.tell();
    }
}
