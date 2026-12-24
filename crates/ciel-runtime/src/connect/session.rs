//! Moves music between this computer and a phone. This player's state goes to every
//! connected phone; a phone can load and control music here; "Play on" sends the queue to
//! a phone and turns this computer into its remote.

use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use ciel_core::{
    connect::protocol::{ConnectTrack, Control, Load, Message, State, is_portable, queue_window},
    model::Track,
    player::{Entry, Repeat, Source, SourceKind, Tier},
};

use super::{devices::Devices, remote::Playing};
use crate::player::{Player, Shown};

const TICK: Duration = Duration::from_millis(250);
const DRIFT_MS: i64 = 250;
const RESEND: Duration = Duration::from_secs(15);

#[derive(Default)]
pub(super) struct Inner {
    /// The phone this computer is the remote of.
    pub(super) remote: Option<String>,
    /// The phone whose music plays here, and whose controls are obeyed.
    pub(super) serving_for: Option<String>,
    pub(super) entries: Vec<Entry>,
    pub(super) at: usize,
    /// Where each song of the last window sent stands in the whole queue.
    pub(super) positions: Vec<usize>,
    pub(super) playing: bool,
    pub(super) loading: bool,
    pub(super) duration: u32,
    pub(super) volume: f64,
    pub(super) repeat: Repeat,
    pub(super) shuffle: bool,
    karaoke: (bool, f64),
    pub(super) last_state: Option<(State, Instant)>,
    pub(super) last_queue: Option<(Vec<String>, i64)>,
    pub(super) force: bool,
}

#[derive(Clone)]
pub struct Session {
    pub devices: Devices,
    pub(super) player: Arc<Player>,
    pub(super) inner: Arc<Mutex<Inner>>,
    toast: Arc<dyn Fn(String) + Send + Sync>,
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn repeat_name(repeat: Repeat) -> &'static str {
    match repeat {
        Repeat::Off => "off",
        Repeat::All => "all",
        Repeat::One => "one",
    }
}

fn from_phone(name: &str) -> Source {
    Source {
        title: format!("From {name}"),
        kind: SourceKind::Other,
        id: None,
    }
}

/// The songs this computer can play, and where the one wanted ended up among them.
fn portable(tracks: &[ConnectTrack], index: i64) -> (Vec<Track>, Option<usize>) {
    let kept: Vec<(usize, &ConnectTrack)> = tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| is_portable(&t.id))
        .collect();
    let at = kept.iter().position(|(i, _)| *i as i64 == index);
    (kept.into_iter().map(|(_, t)| Track::from(t)).collect(), at)
}

impl Session {
    pub fn new(
        devices: Devices,
        player: Arc<Player>,
        toast: impl Fn(String) + Send + Sync + 'static,
    ) -> Self {
        Self {
            devices,
            player,
            inner: Arc::default(),
            toast: Arc::new(toast),
        }
    }

    pub fn remote(&self) -> Option<String> {
        lock(&self.inner).remote.clone()
    }

    /// What the player says; called on its thread.
    pub fn look(&self, shown: &Shown) {
        let mut inner = lock(&self.inner);
        match shown {
            Shown::Now(now) => {
                (inner.playing, inner.loading, inner.duration) =
                    (now.playing, now.loading, now.duration);
                (inner.volume, inner.repeat, inner.shuffle) = (
                    if now.muted { 0.0 } else { now.volume },
                    now.repeat,
                    now.shuffle,
                );
                inner.karaoke = (now.karaoke, now.karaoke_level);
            }
            Shown::Queue(entries, at) => (inner.entries, inner.at) = (entries.clone(), *at),
        }
    }

    /// Tells the phones what plays here, whenever it changes and every 15 s.
    pub fn run(&self) {
        let session = self.clone();
        thread::spawn(move || {
            loop {
                thread::sleep(TICK);
                session.publish();
            }
        });
    }

    fn state(&self, inner: &Inner) -> State {
        let track = inner
            .entries
            .get(inner.at)
            .map(|entry| ConnectTrack::from(&entry.track));
        let here = self
            .player
            .clock
            .now()
            .filter(|(id, ..)| track.as_ref().is_some_and(|t| &t.id == id));
        let active = inner.remote.is_none() && track.is_some();
        State {
            active,
            playing: active && (inner.playing || inner.loading),
            buffering: inner.loading,
            ended: false,
            track,
            position_ms: here.map_or(0, |(_, seconds, _)| (seconds.max(0.0) * 1000.0) as u64),
            duration_ms: u64::from(inner.duration) * 1000,
            volume: inner.volume,
            repeat: repeat_name(inner.repeat).into(),
            shuffle: inner.shuffle,
            rate: Some(1.0),
            karaoke: Some(inner.karaoke.0),
            karaoke_level: Some(inner.karaoke.1),
        }
    }

    fn publish(&self) {
        let peers = self.devices.connected();
        if peers.is_empty() {
            return;
        }
        let mut inner = lock(&self.inner);
        let state = self.state(&inner);
        let force = std::mem::take(&mut inner.force);
        let same = inner.last_state.as_ref().is_some_and(|(before, at)| {
            let ran = if before.playing && !before.buffering {
                at.elapsed().as_millis() as i64
            } else {
                0
            };
            let expected = before.position_ms as i64 + ran;
            State {
                position_ms: 0,
                ..before.clone()
            } == State {
                position_ms: 0,
                ..state.clone()
            } && (expected - state.position_ms as i64).abs() <= DRIFT_MS
                && at.elapsed() < RESEND
        });
        if force || !same {
            inner.last_state = Some((state.clone(), Instant::now()));
            for peer in &peers {
                self.devices.send(peer, Message::State(state.clone()));
            }
        }
        if inner.remote.is_some() {
            return;
        }
        let ids: Vec<&str> = inner
            .entries
            .iter()
            .map(|entry| entry.track.video_id.as_str())
            .collect();
        let (positions, index) = queue_window(&ids, inner.at);
        let key = (
            positions
                .iter()
                .map(|&i| ids[i].to_owned())
                .collect::<Vec<_>>(),
            index,
        );
        if force || inner.last_queue.as_ref() != Some(&key) {
            let tracks: Vec<ConnectTrack> = positions
                .iter()
                .map(|&i| ConnectTrack::from(&inner.entries[i].track))
                .collect();
            (inner.positions, inner.last_queue) = (positions, Some(key));
            for peer in &peers {
                self.devices.send(
                    peer,
                    Message::Queue {
                        tracks: tracks.clone(),
                        index,
                    },
                );
            }
        }
    }

    fn name_of(&self, id: &str) -> String {
        self.devices
            .list()
            .into_iter()
            .find(|device| device.id == id)
            .map_or_else(|| "your phone".into(), |device| device.name)
    }

    /// What a phone says; called on its link's thread.
    pub fn heard(&self, from: &str, message: Message) {
        let serving = lock(&self.inner).serving_for.as_deref() == Some(from);
        match message {
            Message::Load(load) => self.load_here(from, load),
            Message::Control(control) if serving || self.take_on(from) => self.obey(control),
            Message::Release { .. } if serving => {
                lock(&self.inner).serving_for = None;
                self.player.set_playing(false);
            }
            Message::Queue { tracks, index } if serving && lock(&self.inner).remote.is_none() => {
                let playing = {
                    let inner = lock(&self.inner);
                    inner
                        .entries
                        .get(inner.at)
                        .map(|e| e.track.video_id.clone())
                };
                if playing.is_some()
                    && tracks.get(index.max(0) as usize).map(|t| &t.id) == playing.as_ref()
                {
                    let upcoming: Vec<(Track, Tier)> = tracks[index as usize + 1..]
                        .iter()
                        .filter(|t| is_portable(&t.id))
                        .map(|t| (Track::from(t), Tier::Context))
                        .collect();
                    self.player
                        .edit(move |queue, _| queue.set_upcoming(upcoming));
                }
            }
            _ => {}
        }
    }

    fn take_on(&self, from: &str) -> bool {
        let mut inner = lock(&self.inner);
        // A phone following this computer's own music sends controls without ever having
        // sent a queue: it becomes the remote, unless another device already has that part.
        let free = inner.serving_for.is_none() && inner.remote.is_none();
        if free {
            (inner.serving_for, inner.force) = (Some(from.to_owned()), true);
        }
        free
    }

    fn load_here(&self, from: &str, load: Load) {
        let (tracks, at) = portable(&load.tracks, load.index);
        let Some(at) = at else {
            self.devices.send(
                from,
                Message::Error {
                    code: "unplayable".into(),
                    message: None,
                },
            );
            return;
        };
        let name = self.name_of(from);
        {
            let mut inner = lock(&self.inner);
            (inner.remote, inner.serving_for, inner.force) = (None, Some(from.to_owned()), true);
        }
        let source = from_phone(&name);
        self.player.set_phone(None);
        // shortcut: the seek relies on the player handling commands in order. If a song
        // starts at 0 on a slow network, seek after it has loaded.
        self.player
            .edit(move |queue, _| queue.play_list(tracks, at, &source));
        self.player.seek(load.position_ms as f64 / 1000.0);
        self.player.set_playing(load.playing);
        (self.toast)(format!("Playing here, from {name}"));
    }

    /// "Play on": the queue goes to the phone, and this computer becomes its remote.
    pub fn play_on(&self, id: &str) {
        let inner = lock(&self.inner);
        let ids: Vec<&str> = inner
            .entries
            .iter()
            .map(|entry| entry.track.video_id.as_str())
            .collect();
        let (positions, index) = queue_window(&ids, inner.at);
        if inner.entries.get(inner.at).is_some() && index < 0 {
            return (self.toast)("This song can’t play on the phone".into());
        }
        let load = Load {
            tracks: positions
                .iter()
                .map(|&i| ConnectTrack::from(&inner.entries[i].track))
                .collect(),
            index,
            position_ms: self.state(&inner).position_ms,
            playing: inner.playing || inner.loading,
            repeat: Some(repeat_name(inner.repeat).into()),
            shuffle: None,
        };
        let empty = inner.entries.is_empty();
        drop(inner);
        if !empty && !self.devices.send(id, Message::Load(load)) {
            return (self.toast)(format!("Couldn’t reach {}", self.name_of(id)));
        }
        self.player.set_playing(false);
        self.player.set_phone(Some(Arc::new(Playing {
            devices: self.devices.clone(),
            id: id.to_owned(),
            source: from_phone(&self.name_of(id)),
        })));
        let mut inner = lock(&self.inner);
        (inner.remote, inner.serving_for, inner.force) = (Some(id.to_owned()), None, true);
    }

    /// Brings the music back from the phone this computer is the remote of.
    pub fn take_back(&self) {
        let Some(id) = lock(&self.inner).remote.take() else {
            return;
        };
        self.devices
            .send(&id, Message::Release { stop: Some(true) });
        self.player.set_phone(None);
        lock(&self.inner).force = true;
        let live = self
            .devices
            .book
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .live
            .get(&id)
            .cloned();
        let Some((tracks, index)) = live.as_ref().and_then(|live| live.queue.clone()) else {
            return;
        };
        let (tracks, Some(at)) = portable(&tracks, index) else {
            return (self.toast)("That song can’t play on this computer".into());
        };
        let (position, playing) =
            live.and_then(|live| live.state)
                .map_or((0.0, true), |(state, at)| {
                    let ran = if state.playing && !state.buffering {
                        at.elapsed().as_millis() as u64
                    } else {
                        0
                    };
                    ((state.position_ms + ran) as f64 / 1000.0, state.playing)
                });
        let source = from_phone(&self.name_of(&id));
        self.player
            .edit(move |queue, _| queue.play_list(tracks, at, &source));
        self.player.seek(position);
        self.player.set_playing(playing);
    }

    /// One of the remote's buttons, sent to the phone.
    pub fn control(&self, control: Control) {
        if let Some(id) = self.remote() {
            self.devices.send(&id, Message::Control(control));
        }
    }

    /// The phone this computer was the remote of has gone.
    pub fn gone(&self, connected: &[String]) {
        let mut inner = lock(&self.inner);
        if inner
            .remote
            .as_ref()
            .is_some_and(|id| !connected.contains(id))
        {
            inner.remote = None;
            self.player.set_phone(None);
        }
        if inner
            .serving_for
            .as_ref()
            .is_some_and(|id| !connected.contains(id))
        {
            inner.serving_for = None;
        }
    }
}
