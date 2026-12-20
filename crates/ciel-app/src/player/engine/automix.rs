//! AutoMix in the player: Ciel Desktop's `engine/autodj.ts`. With both songs analysed,
//! the loop mix is prepared a while before the end, and the mix is put in the mixer's
//! hands a few seconds before it starts; halfway through, the next song is the one
//! playing.
//
// From AutoMix (https://github.com/heydavidf/automix), Copyright (C) 2026 David Finnegan.
// AGPL-3.0-only: see crates/ciel-audio/src/automix/LICENSE-AGPL and NOTICE.md.

use std::{sync::Arc, thread};

use anyhow::Result;
use ciel_audio::Song;
use ciel_audio::{
    RATE,
    automix::{
        Clock, Deck, IN_REGION_SEC, Incoming, LoopPlan, LoopTimes, Mix, Now, OUT_REGION_SEC,
        OUT_SEARCH_SEC, Plan, Region, Style, Track, mix_out_window, plan, plan_loop_mix,
    },
};
use ciel_core::player::Repeat;

use super::{Engine, Front};
use crate::player::{Order, analyser::Analyser, loading::Loaded};

/// The loop mix is prepared (bars chosen, both songs' stretches decoded) from this far before the end.
const PREPARE_LOOP_SEC: f64 = OUT_SEARCH_SEC + 40.0;
/// The outgoing loop starts at least this far ahead of the playhead when it's chosen.
const LOOP_SETUP_SEC: f64 = 15.0;
/// The mix is planned and the next song opened this long before it starts.
const SCHEDULE_WINDOW_SEC: f64 = 12.0;
const EMERGENCY_REMAINING_SEC: f64 = 10.0;
/// How long the player gives itself to put a mix in place.
const AHEAD_SEC: f64 = 0.5;

pub struct Prepared {
    pair: (String, String),
    plan: LoopPlan,
    out: Arc<Region>,
    inn: Arc<Region>,
}

enum Waiting {
    Blend { force: bool },
    Loop(Box<Prepared>),
}

struct Running {
    clock: Arc<Clock>,
    handoff: f64,
    end: f64,
    incoming: Option<(Song, f64)>,
    looped: Option<(Box<Prepared>, LoopTimes)>,
    /// How far a stretched song's own count runs ahead of what's heard.
    offset: f64,
    style: Style,
}

pub struct AutoMix {
    analyser: Analyser,
    pair: Option<(String, String)>,
    preparing: bool,
    prepared: Option<Box<Prepared>>,
    waiting: Option<(u64, Waiting)>,
    gave_up: bool,
    running: Option<Running>,
    offset: f64,
    /// The stretch of the playing song the next mix covers, in its seconds.
    pub window: Option<(f64, f64)>,
}

impl AutoMix {
    pub fn new(analyser: Analyser) -> Self {
        Self {
            analyser,
            pair: None,
            preparing: false,
            prepared: None,
            waiting: None,
            gave_up: false,
            running: None,
            offset: 0.0,
            window: None,
        }
    }

    /// A mix is under way: the songs are the mixer's until it's over.
    pub fn holds(&self) -> bool {
        self.running.is_some()
    }

    /// How the coming or running mix goes, for stats for nerds.
    pub fn describe(&self) -> Option<String> {
        let running = self.running.as_ref().map(|r| r.style);
        let style = running.or(self.prepared.as_ref().map(|_| Style::Loop))?;
        Some(format!("{style:?}").to_lowercase())
    }
}

impl Engine {
    /// Each look: the analyses, the loop mix, and the mix itself when its time comes.
    pub(super) fn mix_ahead(&mut self) {
        if self.automix.running.is_some() {
            return self.follow_mix();
        }
        let wanted = self.settings.automix
            && !self.karaoke.on
            && self.playing
            && self.queue.repeat() != Repeat::One;
        let (Some(front), Some(id)) = (
            &self.front,
            self.queue.current().map(|e| e.track.video_id.clone()),
        ) else {
            return;
        };
        if !wanted || self.waiting_for.is_some() {
            self.automix.window = None;
            return;
        }
        self.automix.analyser.request(&id);
        let Some(next_id) = self.queue.upcoming().map(|t| t.video_id.clone()) else {
            self.automix.window = None;
            return;
        };
        self.automix.analyser.request(&next_id);
        let pair = (id.clone(), next_id.clone());
        if self.automix.pair.as_ref() != Some(&pair) {
            (
                self.automix.prepared,
                self.automix.preparing,
                self.automix.gave_up,
                self.automix.waiting,
            ) = (None, false, false, None);
            self.automix.pair = Some(pair.clone());
        }
        if self.automix.waiting.is_some() || self.automix.gave_up {
            return;
        }
        let (current, next) = (
            self.automix.analyser.get(&id),
            self.automix.analyser.get(&next_id),
        );
        let position = front.song.position() - self.automix.offset;
        let duration = self.duration();
        let out = current
            .as_ref()
            .map_or_else(|| Track::stub(&id, duration), |t| t.as_outgoing());
        if let (Some(_), Some(next)) = (&current, &next)
            && !self.automix.preparing
            && duration - position < PREPARE_LOOP_SEC
        {
            self.automix.preparing = true;
            self.prepare_loop(pair, out.clone(), (**next).clone(), position);
        }
        self.automix
            .prepared
            .take_if(|p| p.plan.out.loop_.0 <= position + 1.0);
        let (start, end) = match &self.automix.prepared {
            Some(prepared) => prepared.plan.out.loop_,
            None => {
                let (start, end, _) =
                    mix_out_window(&out, next.as_deref(), self.settings.automix_bars, 1.0);
                (start, end)
            }
        };
        self.automix.window = (current.is_some() && next.is_some()).then_some((start, end));
        let emergency = duration - position < EMERGENCY_REMAINING_SEC;
        if start - position < SCHEDULE_WINDOW_SEC || emergency {
            let next = next.map_or_else(|| Track::stub(&next_id, 0.0), |t| (*t).clone());
            let force = start - position >= SCHEDULE_WINDOW_SEC;
            self.open_incoming(&out, &next, position, force);
        }
    }

    /// Opens the next song where the mix will start it.
    fn open_incoming(&mut self, out: &Track, next: &Track, position: f64, force: bool) {
        let (from, waiting) = match self.automix.prepared.take() {
            Some(prepared) => (
                prepared.plan.times().element_track_time,
                Waiting::Loop(prepared),
            ),
            None => {
                let plan = plan(
                    out,
                    next,
                    self.settings.automix_bars,
                    self.now(position),
                    force,
                );
                (start_of(&plan), Waiting::Blend { force })
            }
        };
        let ticket = self.loader.load(&next.key, from);
        self.automix.waiting = Some((ticket, waiting));
    }

    fn now(&self, position: f64) -> Now {
        Now {
            position,
            rate: 1.0,
            ahead: AHEAD_SEC,
        }
    }

    /// The next song arrived for a mix: the mix goes to the mixer. False when it wasn't for one.
    pub(super) fn mix_arrived(&mut self, ticket: u64, song: &mut Option<Result<Loaded>>) -> bool {
        let Some((_, waiting)) = self.automix.waiting.take_if(|(t, _)| *t == ticket) else {
            return false;
        };
        let loaded = song.take();
        self.automix.gave_up = self.put_in_mixer(waiting, loaded).is_none();
        true
    }

    fn put_in_mixer(&mut self, waiting: Waiting, loaded: Option<Result<Loaded>>) -> Option<()> {
        let Loaded {
            mut song,
            mut voice,
            seconds,
        } = loaded?.ok()?;
        let (id, next_id) = self.automix.pair.clone()?;
        let still = self.queue.current().is_some_and(|e| e.track.video_id == id)
            && self.queue.upcoming().is_some_and(|t| t.video_id == next_id);
        let front = self.front.as_ref().filter(|_| still)?;
        let position = front.song.position() - self.automix.offset;
        let speaker = self.speaker.as_ref()?;
        let running = match waiting {
            Waiting::Loop(prepared) => {
                // `song` was opened where the incoming song plays on by itself
                let start = prepared.plan.out.loop_.0;
                (start > position + AHEAD_SEC).then_some(())?;
                let start_at = front.song.frame_at(start);
                let (mix, clock) = Mix::looped(
                    prepared.plan.clone(),
                    prepared.out.clone(),
                    prepared.inn.clone(),
                    voice,
                    start_at,
                );
                speaker.mix(mix);
                let times = prepared.plan.times();
                Running {
                    clock,
                    handoff: times.handoff,
                    end: times.element + 0.025,
                    incoming: Some((song, seconds)),
                    looped: Some((prepared, times)),
                    offset: 0.0,
                    style: Style::Loop,
                }
            }
            Waiting::Blend { force } => {
                let out = self
                    .automix
                    .analyser
                    .get(&id)
                    .map_or_else(|| Track::stub(&id, self.duration()), |t| t.as_outgoing());
                let next = self
                    .automix
                    .analyser
                    .get(&next_id)
                    .map_or_else(|| Track::stub(&next_id, seconds), |t| (*t).clone());
                let plan = plan(
                    &out,
                    &next,
                    self.settings.automix_bars,
                    self.now(position),
                    force,
                );
                (plan.mix_out > position + 0.1).then_some(())?;
                // planned again now: a crossfade starts from now, so its song may be elsewhere
                let from = start_of(&plan);
                if (song.position() - from).abs() > 0.02 {
                    voice = song.seek(from);
                }
                let (incoming, offset) = match plan.style {
                    Style::Blend => {
                        let missing =
                            ((Deck::lead() - plan.mix_in).max(0.0) * f64::from(RATE)) as usize;
                        (
                            Incoming::stretched(Deck::song(voice, plan.rate, missing)),
                            Deck::lag(plan.rate),
                        )
                    }
                    _ => (Incoming::plain(voice), 0.0),
                };
                let (mix, clock) =
                    Mix::blend(plan.clone(), incoming, front.song.frame_at(plan.mix_out));
                speaker.mix(mix);
                Running {
                    clock,
                    handoff: plan.duration / 2.0,
                    end: plan.duration,
                    incoming: Some((song, seconds)),
                    looped: None,
                    offset,
                    style: plan.style,
                }
            }
        };
        self.automix.running = Some(running);
        Some(())
    }

    /// Halfway, the next song becomes the one playing; at the end the mix is over.
    fn follow_mix(&mut self) {
        let Some(running) = &mut self.automix.running else {
            return;
        };
        let Some(seconds) = running.clock.seconds() else {
            return;
        };
        if seconds >= running.handoff
            && let Some((song, seconds)) = running.incoming.take()
        {
            self.automix.offset = running.offset;
            self.reporter.finish();
            self.queue.next(true);
            self.by_itself = true;
            self.front = Some(Front { song, seconds });
            self.queue.started();
        }
        if seconds >= running.end + 0.3 {
            self.automix.running = None;
            self.automix.pair = None;
        }
    }

    /// Where the playing song is while a loop mix plays it from a deck.
    pub(super) fn mix_position(&self) -> Option<f64> {
        let running = self.automix.running.as_ref()?;
        let (prepared, times) = running.looped.as_ref()?;
        prepared
            .plan
            .position(times, running.incoming.is_some(), running.clock.seconds()?)
    }

    pub(super) fn heard_offset(&self) -> f64 {
        // shortcut: Karaoke's delay counts from the moment it's turned on, not when the speaker takes it
        self.karaoke.latency() + self.automix.offset
    }

    /// The listener took over (a seek, another song): the mix is dropped, and what they
    /// asked for plays from the song in front.
    pub(super) fn cancel_mix(&mut self) {
        (
            self.automix.waiting,
            self.automix.prepared,
            self.automix.pair,
            self.automix.running,
        ) = (None, None, None, None);
        (
            self.automix.offset,
            self.automix.preparing,
            self.automix.gave_up,
        ) = (0.0, false, false);
    }

    fn prepare_loop(&self, pair: (String, String), out: Track, next: Track, position: f64) {
        let analyser = self.automix.analyser.clone();
        thread::spawn(move || {
            let region = |id: &str, from: f64, to: f64| -> Option<Arc<Region>> {
                let bytes = analyser
                    .bytes(id)
                    .map(Ok)
                    .unwrap_or_else(|| analyser.fetch(id).map(Arc::new))
                    .ok()?;
                let frames = ciel_audio::decode_all(std::io::Cursor::new(bytes.to_vec())).ok()?;
                let to = to.min(frames.len() as f64 / f64::from(RATE));
                Some(Arc::new(Region::of(&frames, from.max(0.0), to)))
            };
            // One song decoded at a time, and only the stretch its deck plays kept.
            let prepared = region(
                &out.key,
                out.duration_sec - OUT_REGION_SEC,
                out.duration_sec,
            )
            .and_then(|out_region| {
                let in_region = region(&next.key, 0.0, IN_REGION_SEC)?;
                let plan = plan_loop_mix(
                    &out,
                    &out_region,
                    &next,
                    &in_region,
                    position + LOOP_SETUP_SEC,
                    None,
                    None,
                )?;
                Some(Box::new(Prepared {
                    pair: pair.clone(),
                    plan,
                    out: out_region,
                    inn: in_region,
                }))
            });
            analyser.send(Order::LoopPrepared(pair, prepared));
        });
    }

    pub(super) fn loop_prepared(
        &mut self,
        pair: (String, String),
        prepared: Option<Box<Prepared>>,
    ) {
        if self.automix.pair.as_ref() == Some(&pair) && self.automix.waiting.is_none() {
            self.automix.prepared = prepared.filter(|p| p.pair == pair);
        }
    }
}

/// Where the incoming song is opened: a stretched one a little early, for its deck.
fn start_of(plan: &Plan) -> f64 {
    match plan.style {
        Style::Blend => (plan.mix_in - Deck::lead()).max(0.0),
        _ => plan.mix_in,
    }
}
