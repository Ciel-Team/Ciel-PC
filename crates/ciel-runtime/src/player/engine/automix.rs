//! AutoMix in the player. With both songs analysed, the loop mix is prepared ahead of
//! time and handed to the mixer a few seconds before it starts. Halfway through, the next
//! song becomes the current one.
//
// From AutoMix (https://github.com/heydavidf/automix), Copyright (C) 2026 David Finnegan.
// AGPL-3.0-only: see crates/ciel-audio/src/automix/LICENSE-AGPL and NOTICE.txt.

mod overview;
mod prepare;

use std::sync::Arc;

use anyhow::Result;
use ciel_audio::{
    RATE, Song,
    automix::{
        Clock, Deck, Incoming, LoopTimes, Mix, Now, OUT_SEARCH_SEC, Plan, Style, Track,
        mix_out_window, plan,
    },
};
use ciel_core::player::Repeat;

use super::{Engine, Front};
use crate::player::{analyser::Analyser, loading::Loaded};
pub use overview::{Overview, Side};
pub use prepare::Prepared;

/// The loop mix is prepared (bars chosen, both songs' stretches decoded) from this far
/// before the end.
const PREPARE_LOOP_SEC: f64 = OUT_SEARCH_SEC + 40.0;
/// The mix is planned and the next song opened this long before it starts.
const SCHEDULE_WINDOW_SEC: f64 = 12.0;
const EMERGENCY_REMAINING_SEC: f64 = 10.0;
/// How long the player gives itself to put a mix in place.
const AHEAD_SEC: f64 = 0.5;

enum Waiting {
    Blend { force: bool },
    Loop(Box<Prepared>),
}

struct Running {
    clock: Arc<Clock>,
    /// What is heard, for the overview: a loop mix described as a normal plan, as version
    /// 2 did.
    plan: Plan,
    handoff: f64,
    incoming: Option<(Song, f64)>,
    looped: Option<(Box<Prepared>, LoopTimes)>,
    /// How far a stretched song's own count runs ahead of what's heard.
    offset: f64,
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

    /// Both songs are heard right now.
    pub fn mixing(&self) -> bool {
        let running = self.running.as_ref();
        running.is_some_and(|r| r.clock.seconds().is_some_and(|s| s < r.plan.duration))
    }

    /// How the coming or running mix goes, for stats for nerds.
    pub fn describe(&self) -> Option<String> {
        let running = self.running.as_ref().map(|r| r.plan.style);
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
        let queued = self.queued(&next.key);
        let ticket = self.loader.load(&queued, from);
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
            about,
        } = loaded?.ok()?;
        let (id, next_id) = self.automix.pair.clone()?;
        self.hear(next_id.clone(), about);
        let still = self.queue.current().is_some_and(|e| e.track.video_id == id)
            && self.queue.upcoming().is_some_and(|t| t.video_id == next_id);
        let front = self.front.as_ref().filter(|_| still)?;
        let position = front.song.position() - self.automix.offset;
        // A song that started with changed speed is still on its deck, back at normal
        // speed by now.
        let held = if self.automix.offset > 0.0 {
            Deck::lag(1.0)
        } else {
            0.0
        };
        let start_at = |seconds: f64| front.song.frame_at(seconds + held);
        let speaker = self.speaker.as_ref()?;
        let running = match waiting {
            Waiting::Loop(prepared) => {
                // `song` was opened where the incoming song continues on its own.
                let start = prepared.plan.out.loop_.0;
                (start > position + AHEAD_SEC).then_some(())?;
                let (mix, clock) = Mix::looped(
                    prepared.plan.clone(),
                    prepared.out.clone(),
                    prepared.inn.clone(),
                    voice,
                    start_at(start),
                );
                speaker.mix(mix);
                let times = prepared.plan.times();
                Running {
                    clock,
                    plan: prepared.as_plan(&times),
                    handoff: times.handoff,
                    incoming: Some((song, seconds)),
                    looped: Some((prepared, times)),
                    offset: 0.0,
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
                // Plan again now: a crossfade starts immediately, so the song may be at a
                // different place.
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
                let (mix, clock) = Mix::blend(plan.clone(), incoming, start_at(plan.mix_out));
                speaker.mix(mix);
                Running {
                    clock,
                    handoff: plan.duration / 2.0,
                    plan,
                    incoming: Some((song, seconds)),
                    looped: None,
                    offset,
                }
            }
        };
        self.automix.running = Some(running);
        Some(())
    }

    /// Halfway, the next song becomes the one playing; at the end the mix is over.
    fn follow_mix(&mut self) {
        let next = self.queue.upcoming().map(|track| &track.video_id);
        let mixed = self.automix.pair.as_ref().map(|(_, next)| next);
        let Some(running) = &mut self.automix.running else {
            return;
        };
        if running.incoming.is_some() && next != mixed {
            // The queue changed, so this mix would lead to the wrong song.
            return self.leave_mix();
        }
        // `over` is read first, so that a mix that is over has its last time read.
        let (over, Some(seconds)) = (running.clock.over(), running.clock.seconds()) else {
            return;
        };
        self.automix.window = None;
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
        if over {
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
        // shortcut: Karaoke's delay is counted from when it is turned on, not from when
        // the speaker starts using it.
        self.karaoke.latency() + self.automix.offset
    }

    /// Takes a mix back out of the speaker and plays the song in front by itself.
    pub(super) fn leave_mix(&mut self) {
        if self.automix.holds() || self.automix.offset > 0.0 {
            self.seek(self.position());
        } else {
            self.cancel_mix();
        }
    }

    /// Plans the coming mix again; one already being heard goes on.
    pub(super) fn plan_again(&mut self) {
        if !self.automix.holds() {
            self.automix.pair = None;
        }
    }

    /// The user took over (seek or another song): drop the mix and play what they asked
    /// for.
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
}

/// Where the incoming song is opened: a stretched one a little early, for its deck.
fn start_of(plan: &Plan) -> f64 {
    match plan.style {
        Style::Blend => (plan.mix_in - Deck::lead()).max(0.0),
        _ => plan.mix_in,
    }
}
