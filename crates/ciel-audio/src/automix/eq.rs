//! A DJ mixer channel's tone controls, as the Web Audio filters Ciel Desktop mixed with:
//! a bass shelf at 250 Hz, a treble shelf at 4 kHz, and the filter mix's high- and
//! low-pass sweeps (open, so unheard, the rest of the time).
//
// From AutoMix (https://github.com/heydavidf/automix), Copyright (C) 2026 David Finnegan.
// AGPL-3.0-only: see LICENSE-AGPL and NOTICE.md in this folder.

use std::f64::consts::{SQRT_2, TAU};

use crate::{Frame, RATE};

/// Filters are recalculated this often, in frames: smooth enough for a sweep.
const STEP: u32 = 32;
pub const OPEN_LOW_HZ: f64 = 20.0;
pub const OPEN_HIGH_HZ: f64 = 20_000.0;

#[derive(Clone, Copy, Default)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    state: [[f64; 2]; 2],
}

#[derive(Clone, Copy)]
enum Kind {
    LowShelf,
    HighShelf,
    HighPass,
    LowPass,
}

impl Biquad {
    /// The Web Audio API's formulas (from the Audio EQ Cookbook): shelves with a slope of
    /// 1, passes with a Q of 0.7 dB.
    fn set(&mut self, kind: Kind, hz: f64, db: f64) {
        let w = TAU * hz / f64::from(RATE);
        let (sin, cos) = w.sin_cos();
        let a = 10f64.powf(db / 40.0);
        let [b0, b1, b2, a0, a1, a2] = match kind {
            Kind::LowShelf | Kind::HighShelf => {
                let alpha = sin / 2.0 * SQRT_2;
                let root = 2.0 * a.sqrt() * alpha;
                let s = if matches!(kind, Kind::LowShelf) {
                    1.0
                } else {
                    -1.0
                };
                [
                    a * ((a + 1.0) - s * (a - 1.0) * cos + root),
                    s * 2.0 * a * ((a - 1.0) - s * (a + 1.0) * cos),
                    a * ((a + 1.0) - s * (a - 1.0) * cos - root),
                    (a + 1.0) + s * (a - 1.0) * cos + root,
                    -s * 2.0 * ((a - 1.0) + s * (a + 1.0) * cos),
                    (a + 1.0) + s * (a - 1.0) * cos - root,
                ]
            }
            Kind::HighPass | Kind::LowPass => {
                let alpha = sin / (2.0 * 10f64.powf(0.7 / 20.0));
                let (edge, mid) = if matches!(kind, Kind::LowPass) {
                    ((1.0 - cos) / 2.0, 1.0 - cos)
                } else {
                    ((1.0 + cos) / 2.0, -(1.0 + cos))
                };
                [edge, mid, edge, 1.0 + alpha, -2.0 * cos, 1.0 - alpha]
            }
        };
        self.b = [b0 / a0, b1 / a0, b2 / a0];
        self.a = [a1 / a0, a2 / a0];
    }

    fn run(&mut self, frame: Frame) -> Frame {
        let mut out = [0.0; 2];
        for (side, sample) in frame.into_iter().enumerate() {
            let x = f64::from(sample);
            let [z1, z2] = &mut self.state[side];
            let y = self.b[0] * x + *z1;
            *z1 = self.b[1] * x - self.a[0] * y + *z2;
            *z2 = self.b[2] * x - self.a[1] * y;
            out[side] = y as f32;
        }
        out
    }
}

/// What the controls are set to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    pub low_db: f64,
    pub high_db: f64,
    pub highpass_hz: f64,
    pub lowpass_hz: f64,
}

impl Tone {
    pub const FLAT: Self = Self {
        low_db: 0.0,
        high_db: 0.0,
        highpass_hz: OPEN_LOW_HZ,
        lowpass_hz: OPEN_HIGH_HZ,
    };
}

pub struct Channel {
    filters: [Biquad; 4],
    tone: Option<Tone>,
    count: u32,
}

impl Default for Channel {
    fn default() -> Self {
        Self {
            filters: [Biquad::default(); 4],
            tone: None,
            count: 0,
        }
    }
}

impl Channel {
    /// `tone` is asked for only every few frames; flat costs nothing.
    pub fn run(&mut self, frame: Frame, tone: impl FnOnce() -> Tone) -> Frame {
        if self.count % STEP == 0 {
            let wanted = tone();
            if self.tone != Some(wanted) {
                let kinds = [
                    (Kind::LowShelf, 250.0, wanted.low_db),
                    (Kind::HighShelf, 4000.0, wanted.high_db),
                    (Kind::HighPass, wanted.highpass_hz, 0.0),
                    (Kind::LowPass, wanted.lowpass_hz, 0.0),
                ];
                for (filter, (kind, hz, db)) in self.filters.iter_mut().zip(kinds) {
                    filter.set(kind, hz, db);
                }
                self.tone = Some(wanted);
            }
        }
        self.count = self.count.wrapping_add(1);
        if self.tone == Some(Tone::FLAT) {
            return frame;
        }
        self.filters
            .iter_mut()
            .fold(frame, |frame, filter| filter.run(frame))
    }
}

/// From `a` to `b` over [start, start + length), held either side.
pub fn ramp(t: f64, start: f64, length: f64, a: f64, b: f64) -> f64 {
    let x = if length <= 0.0 {
        f64::from(u8::from(t >= start))
    } else {
        ((t - start) / length).clamp(0.0, 1.0)
    };
    a + (b - a) * x
}

/// As `ramp`, but even steps in pitch: how a filter sweep is heard.
pub fn sweep(t: f64, start: f64, length: f64, a: f64, b: f64) -> f64 {
    let x = if length <= 0.0 {
        f64::from(u8::from(t >= start))
    } else {
        ((t - start) / length).clamp(0.0, 1.0)
    };
    a * (b / a).powf(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(hz: f64, tone: Tone) -> f64 {
        let mut channel = Channel::default();
        let rate = f64::from(RATE);
        let out: Vec<f32> = (0..RATE)
            .map(|i| channel.run([(f64::from(i) * hz * TAU / rate).sin() as f32; 2], || tone)[0])
            .collect();
        let tail = &out[out.len() / 2..];
        (tail.iter().map(|s| f64::from(s * s)).sum::<f64>() / tail.len() as f64 * 2.0).sqrt()
    }

    #[test]
    fn the_shelves_and_passes_cut_what_they_should() {
        let db = |v: f64| 20.0 * v.log10();
        let bass_cut = Tone {
            low_db: -12.0,
            ..Tone::FLAT
        };
        assert!((db(level(60.0, bass_cut)) + 11.5).abs() < 0.5);
        assert!(db(level(5000.0, bass_cut)).abs() < 0.2);
        let drained = Tone {
            highpass_hz: 1800.0,
            ..Tone::FLAT
        };
        assert!(db(level(100.0, drained)) < -30.0);
        let muffled = Tone {
            lowpass_hz: 350.0,
            ..Tone::FLAT
        };
        assert!(db(level(5000.0, muffled)) < -40.0 && db(level(80.0, muffled)).abs() < 1.0);
        assert!((sweep(1.0, 0.0, 2.0, 20.0, 2000.0) - 200.0).abs() < 1e-9);
    }
}
