//! Plays a mix: applies the plan's volume, tone and speed changes sample by sample.
//
// From AutoMix (https://github.com/heydavidf/automix), Copyright (C) 2026 David Finnegan,
// and Ciel's loop mix. AGPL-3.0-only: see LICENSE-AGPL and NOTICE.txt in this folder.

use std::{
    f64::consts::FRAC_PI_2,
    sync::{
        Arc,
        atomic::{
            AtomicBool, AtomicU64,
            Ordering::{Acquire, Relaxed, Release},
        },
    },
};

use super::{
    Deck, LoopPlan, LoopTimes, Plan, Region, Style,
    eq::{Channel, OPEN_HIGH_HZ, OPEN_LOW_HZ, Tone, ramp, sweep},
};
use crate::{Frame, RATE, mix::Source, mix::Voice};

const BASS_CUT_DB: f64 = -18.0;
/// Two identical sounds crossed this fast are heard as one.
const HANDOVER_SEC: f64 = 0.025;
const FILTER_HP_END_HZ: f64 = 1800.0;
const FILTER_LP_START_HZ: f64 = 350.0;
const LOOP_HP_END_HZ: f64 = 1500.0;
const GLIDE_STEPS: u32 = 8;
const GLIDE_STEP_SEC: f64 = 3.0;

/// Frames since the mix started, for the app; `u64::MAX` before it starts.
#[derive(Debug)]
pub struct Clock {
    frames: AtomicU64,
    over: AtomicBool,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            frames: AtomicU64::new(u64::MAX),
            over: AtomicBool::new(false),
        }
    }
}

impl Clock {
    /// Seconds since the mix started, or nothing before then.
    pub fn seconds(&self) -> Option<f64> {
        let frames = self.frames.load(Relaxed);
        (frames != u64::MAX).then(|| frames as f64 / f64::from(RATE))
    }

    /// Whether the mix is done. The count stops there, so it can't be told from the time.
    pub fn over(&self) -> bool {
        self.over.load(Acquire)
    }
}

enum Playing {
    Blend {
        plan: Plan,
        incoming: Source,
    },
    Loop {
        plan: Box<LoopPlan>,
        times: LoopTimes,
        out: Box<Deck>,
        inn: Box<Deck>,
        element: Option<Voice>,
        beat: usize,
    },
}

pub struct Mix {
    /// The outgoing song's frames heard when the mix starts.
    start_at: u64,
    t: u64,
    playing: Playing,
    out_tone: Channel,
    in_tone: Channel,
    clock: Arc<Clock>,
    done: bool,
}

impl Mix {
    /// A blend, filter mix or crossfade. `incoming` is the next song from `plan.mix_in`,
    /// or a deck when its speed is changed. Starts when the outgoing song has played
    /// `start_at` frames.
    pub fn blend(plan: Plan, incoming: Incoming, start_at: u64) -> (Self, Arc<Clock>) {
        let mut incoming = incoming.0;
        if let Source::Deck(deck) = &mut incoming {
            let end = plan.duration * f64::from(RATE);
            let steps: Vec<(u64, f64)> = if (plan.rate - 1.0).abs() < 0.002 {
                vec![((end + 0.5 * f64::from(RATE)) as u64, 1.0)]
            } else {
                (1..=GLIDE_STEPS)
                    .map(|i| {
                        let at = end + f64::from(i) * GLIDE_STEP_SEC * f64::from(RATE);
                        (
                            at as u64,
                            plan.rate + (1.0 - plan.rate) * f64::from(i) / f64::from(GLIDE_STEPS),
                        )
                    })
                    .collect()
            };
            deck.glide(steps);
        }
        Self::new(Playing::Blend { plan, incoming }, start_at)
    }

    /// The loop mix: each deck loops a stretch of its song. `element` is the incoming
    /// song from `times.element_track_time`, which plays on after the loop ends.
    pub fn looped(
        plan: LoopPlan,
        out_region: Arc<Region>,
        in_region: Arc<Region>,
        element: Voice,
        start_at: u64,
    ) -> (Self, Arc<Clock>) {
        let times = plan.times();
        let mut out = Deck::region(out_region, plan.out.loop_.0, plan.beat_input(true, 0).1);
        out.looping(Some(plan.out.loop_));
        let mut inn = Deck::region(in_region, plan.in_.loop_.0, plan.beat_input(false, 0).1);
        inn.looping(Some(plan.in_.loop_));
        let playing = Playing::Loop {
            plan: Box::new(plan),
            times,
            out: Box::new(out),
            inn: Box::new(inn),
            element: Some(element),
            beat: 0,
        };
        Self::new(playing, start_at)
    }

    fn new(playing: Playing, start_at: u64) -> (Self, Arc<Clock>) {
        let clock = Arc::new(Clock::default());
        let mix = Self {
            start_at,
            t: 0,
            playing,
            out_tone: Channel::default(),
            in_tone: Channel::default(),
            clock: clock.clone(),
            done: false,
        };
        (mix, clock)
    }

    /// Produces the next frame in `front`. When the mix ends, the incoming song takes
    /// over.
    pub(crate) fn next(&mut self, front: &mut Option<Source>) -> Frame {
        let Some(out) = front else { return [0.0; 2] };
        // A song that runs out before its mix point starts the mix now, or it never would.
        if self.done || (out.heard() < self.start_at && !out.ran_out()) {
            return out.next();
        }
        let t = self.t as f64 / f64::from(RATE);
        self.t += 1;
        self.clock.frames.store(self.t, Relaxed);
        let (frame, over) = match &mut self.playing {
            Playing::Blend { plan, incoming } => blend(
                plan,
                t,
                out,
                incoming,
                &mut self.out_tone,
                &mut self.in_tone,
            ),
            Playing::Loop {
                plan,
                times,
                out: deck_out,
                inn,
                element,
                beat,
            } => {
                while times.beats.get(*beat).is_some_and(|at| t >= *at) {
                    let total = (plan.total_bars * 4.0).round() as usize;
                    if *beat < total {
                        deck_out.set_rate(plan.beat_input(true, *beat).1);
                        inn.set_rate(plan.beat_input(false, *beat).1);
                    } else if *beat == total {
                        inn.set_rate(1.0);
                        inn.unloop();
                    }
                    *beat += 1;
                }
                looped(
                    plan,
                    times,
                    t,
                    out,
                    deck_out,
                    inn,
                    element.as_mut(),
                    &mut self.out_tone,
                    &mut self.in_tone,
                )
            }
        };
        if over {
            self.done = true;
            self.clock.over.store(true, Release);
            *front = match std::mem::replace(
                &mut self.playing,
                Playing::Blend {
                    plan: dummy(),
                    incoming: Source::Silent,
                },
            ) {
                Playing::Blend { incoming, .. } => Some(incoming),
                Playing::Loop { element, .. } => element.map(Source::Voice),
            };
        }
        frame
    }

    pub(crate) fn over(&self) -> bool {
        self.done
    }
}

/// The incoming song as it sounds in the mix.
pub struct Incoming(pub(crate) Source);

impl Incoming {
    pub fn plain(voice: Voice) -> Self {
        Self(Source::Voice(voice))
    }

    pub fn stretched(deck: Deck) -> Self {
        Self(Source::Deck(Box::new(deck)))
    }
}

fn dummy() -> Plan {
    Plan {
        style: Style::Crossfade,
        mix_out: 0.0,
        mix_in: 0.0,
        duration: 0.0,
        rate: 1.0,
        swap_db: 0.0,
        bar: 0.0,
        reason: None,
    }
}

fn mixed(a: Frame, a_gain: f64, b: Frame, b_gain: f64) -> Frame {
    [0, 1].map(|side| (f64::from(a[side]) * a_gain + f64::from(b[side]) * b_gain) as f32)
}

fn blend(
    plan: &Plan,
    t: f64,
    out: &mut Source,
    incoming: &mut Source,
    out_tone: &mut Channel,
    in_tone: &mut Channel,
) -> (Frame, bool) {
    let d = plan.duration;
    let x = (t / d).clamp(0.0, 1.0) * FRAC_PI_2;
    let swap = f64::from(plan.swap_db);
    let swap_from = d / 2.0 - plan.bar / 2.0;
    let (out_wanted, in_wanted) = match plan.style {
        Style::Blend => (
            Tone {
                low_db: ramp(t, swap_from, plan.bar, 0.0, swap),
                high_db: ramp(t, 0.0, d, 0.0, -8.0),
                ..Tone::FLAT
            },
            Tone {
                low_db: ramp(t, swap_from, plan.bar, swap, 0.0),
                high_db: ramp(t, 0.0, d, -8.0, 0.0),
                ..Tone::FLAT
            },
        ),
        Style::Filter => (
            Tone {
                low_db: ramp(t, swap_from, plan.bar, 0.0, swap),
                highpass_hz: sweep(t, 0.0, d, OPEN_LOW_HZ, FILTER_HP_END_HZ),
                ..Tone::FLAT
            },
            Tone {
                low_db: ramp(t, swap_from, plan.bar, swap, 0.0),
                lowpass_hz: sweep(t, 0.0, d, FILTER_LP_START_HZ, OPEN_HIGH_HZ),
                ..Tone::FLAT
            },
        ),
        Style::Crossfade | Style::Loop => (Tone::FLAT, Tone::FLAT),
    };
    let leaving = out_tone.run(out.next(), || out_wanted);
    let coming = in_tone.run(incoming.next(), || in_wanted);
    (mixed(leaving, x.cos(), coming, x.sin()), t >= d)
}

#[allow(clippy::too_many_arguments)]
fn looped(
    plan: &LoopPlan,
    times: &LoopTimes,
    t: f64,
    front: &mut Source,
    out: &mut Deck,
    inn: &mut Deck,
    element: Option<&mut Voice>,
    out_tone: &mut Channel,
    in_tone: &mut Channel,
) -> (Frame, bool) {
    let beat = |k: usize| times.beats[k.min(times.beats.len() - 1)];
    let enter_end = beat((plan.enter_bars * 4) as usize);
    let ramp_end = beat(((plan.enter_bars + plan.ramp_bars) * 4) as usize);
    let middle = (plan.enter_bars * 4 * 2 + plan.ramp_bars * 4).div_ceil(2) as usize;
    let bar = 4.0 * 60.0 / plan.tempo(middle);
    let swap_from = beat(middle) - bar / 2.0;
    // The outgoing song switches to its deck where the loop starts.
    let handover = ramp(t, 0.0, HANDOVER_SEC, 1.0, 0.0);
    let original = if handover > 0.0 {
        front.next()
    } else {
        [0.0; 2]
    };
    let out_gain = if t < enter_end {
        1.0 - handover
    } else if t < ramp_end {
        ramp(t, enter_end, ramp_end - enter_end, 1.0, 0.6)
    } else {
        ramp(t, ramp_end, times.release - ramp_end, 0.6, 0.0)
    };
    let leaving = if t < times.release + 0.05 {
        let tone = Tone {
            low_db: ramp(t, swap_from, bar, 0.0, BASS_CUT_DB),
            highpass_hz: sweep(
                t,
                ramp_end,
                times.release - ramp_end,
                OPEN_LOW_HZ,
                LOOP_HP_END_HZ,
            ),
            ..Tone::FLAT
        };
        let frame = out.next_frame();
        out_tone.run(frame, || tone)
    } else {
        [0.0; 2]
    };
    let in_gain = if t < enter_end {
        ramp(t, 0.0, enter_end, 0.0, 0.55)
    } else {
        ramp(t, enter_end, ramp_end - enter_end, 0.55, 1.0)
    };
    let element_gain = ramp(t, times.element, HANDOVER_SEC, 0.0, 1.0);
    let coming = in_tone.run(inn.next_frame(), || Tone {
        low_db: ramp(t, swap_from, bar, BASS_CUT_DB, 0.0),
        ..Tone::FLAT
    });
    let own = match element {
        Some(voice) if element_gain > 0.0 => voice.next(),
        _ => [0.0; 2],
    };
    let frame = mixed(
        mixed(original, handover, leaving, out_gain),
        1.0,
        mixed(coming, in_gain * (1.0 - element_gain), own, element_gain),
        1.0,
    );
    (frame, t >= times.element + HANDOVER_SEC)
}

#[cfg(test)]
mod tests;
