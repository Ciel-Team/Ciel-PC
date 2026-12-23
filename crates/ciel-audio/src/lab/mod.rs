//! Audio Lab: equaliser, tone, balance, wide stage, 8D and room reverb, in version 2's
//! order.

mod filters;
mod room;
mod settings;
mod space;

pub use settings::{BANDS, Equalizer, PRESETS, ROOMS, Settings, Spatial};

use filters::{Filter, Glide, Shape};
use room::Room;
use space::{Orbit, Stage};

use crate::{Frame, RATE};

/// The browser recalculates its filters once every this many samples.
const BLOCK: usize = 128;
/// After everything is turned off, the lab keeps running this long so tails can fade out.
const FADING: usize = RATE as usize * 2;

pub struct Lab {
    settings: Settings,
    bands: Vec<(Glide, [Filter; 2], Shape)>,
    headroom: Glide,
    low: (Glide, f32, [Filter; 2], Shape),
    high: (Glide, f32, [Filter; 2], Shape),
    mid: (Glide, Glide, [Filter; 2], Shape),
    balance: [Glide; 2],
    stage: Stage,
    orbit: Orbit,
    room: Room,
    /// Samples left before the lab may be skipped.
    left: usize,
    into_block: usize,
}

impl Lab {
    pub fn new(settings: Settings) -> Self {
        let smooth = |v| Glide::new(v, 0.025);
        let mut lab = Self {
            bands: BANDS
                .iter()
                .map(|_| (smooth(0.0), [Filter::default(); 2], Shape::FLAT))
                .collect(),
            headroom: smooth(1.0),
            low: (
                Glide::new(0.0, 0.008),
                0.5,
                [Filter::default(); 2],
                Shape::FLAT,
            ),
            high: (
                Glide::new(0.0, 0.008),
                0.5,
                [Filter::default(); 2],
                Shape::FLAT,
            ),
            mid: (
                smooth(0.0),
                smooth(0.7),
                [Filter::default(); 2],
                Shape::FLAT,
            ),
            balance: [smooth(1.0), smooth(1.0)],
            stage: Stage::new(),
            orbit: Orbit::new(),
            room: Room::new(&settings),
            left: 0,
            into_block: 0,
            settings: Settings::default(),
        };
        lab.set(settings);
        lab
    }

    pub fn set(&mut self, settings: Settings) {
        let s = settings.normalized();
        let dynamic = s.equalizer && s.equalizer_mode == Equalizer::Dynamic;
        let gains: Vec<f32> = (0..BANDS.len())
            .map(|i| {
                if s.equalizer && !dynamic {
                    s.bands[i]
                } else {
                    0.0
                }
            })
            .collect();
        let tilt = if dynamic { s.tone_x * 1.2 } else { 0.0 };
        let contour = if dynamic { s.tone_y * 1.2 } else { 0.0 };
        let q = if s.tone_focused { 0.9 } else { 0.5 };
        (self.low.0.goal, self.low.1) = (-tilt, q);
        (self.high.0.goal, self.high.1) = (tilt, q);
        self.mid.0.goal = contour;
        self.mid.1.goal = if s.tone_focused { 2.2 } else { 0.7 };
        let balance = if s.equalizer { s.balance } else { 0.0 };
        self.balance[0].goal = 1.0 - balance.max(0.0);
        self.balance[1].goal = 1.0 + balance.min(0.0);
        for (band, gain) in self.bands.iter_mut().zip(&gains) {
            band.0.goal = *gain;
        }
        let loudest = gains
            .iter()
            .copied()
            .fold(tilt.abs() + contour.max(0.0), f32::max);
        self.headroom.goal = 10f32.powf(-loudest.max(0.0) / 20.0);
        self.stage.set(&s);
        self.orbit.set(&s);
        self.room.set(&s);
        if s.changes_sound() || self.settings.changes_sound() {
            self.left = FADING;
        }
        self.settings = s;
    }

    pub fn run(&mut self, frames: &mut [Frame]) {
        if self.left == 0 {
            return;
        }
        if !self.settings.changes_sound() {
            self.left = self.left.saturating_sub(frames.len());
        }
        for frame in frames {
            if self.into_block == 0 {
                self.block();
            }
            self.into_block = (self.into_block + 1) % BLOCK;
            *frame = self.one(*frame);
        }
    }

    fn block(&mut self) {
        for ((gain, _, shape), hz) in self.bands.iter_mut().zip(BANDS) {
            *shape = Shape::peaking(hz, 1.0, gain.skip(BLOCK));
        }
        self.low.3 = Shape::shelf(false, 250.0, self.low.0.skip(BLOCK), self.low.1);
        self.high.3 = Shape::shelf(true, 4000.0, self.high.0.skip(BLOCK), self.high.1);
        let (gain, q) = (self.mid.0.skip(BLOCK), self.mid.1.skip(BLOCK));
        self.mid.3 = Shape::peaking(1000.0, q, gain);
        self.room.block(BLOCK);
    }

    fn one(&mut self, frame: Frame) -> Frame {
        let headroom = self.headroom.next();
        let mut out = frame.map(|x| x * headroom);
        for side in 0..2 {
            let mut x = out[side];
            for (_, filters, shape) in &mut self.bands {
                x = filters[side].run(shape, x);
            }
            x = self.low.2[side].run(&self.low.3, x);
            x = self.mid.2[side].run(&self.mid.3, x);
            x = self.high.2[side].run(&self.high.3, x);
            out[side] = x * self.balance[side].next();
        }
        let out = self.stage.run(out);
        let out = self.orbit.run(out);
        self.room.run(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stands_aside_when_off_and_fades_out_when_turned_off() {
        let mut lab = Lab::new(Settings::default());
        let mut sound: Vec<Frame> = (0..1000).map(|n| [(n as f32).sin(), 0.3]).collect();
        let before = sound.clone();
        lab.run(&mut sound);
        assert!(sound == before);
        lab.set(Settings {
            reverb: true,
            equalizer: true,
            equalizer_mode: Equalizer::Manual,
            bands: vec![6.0; 5],
            ..Settings::default()
        });
        lab.run(&mut sound);
        assert!(sound != before);
        lab.set(Settings::default());
        let mut silence = vec![[0.0; 2]; FADING + BLOCK];
        lab.run(&mut silence);
        let mut after = before.clone();
        lab.run(&mut after);
        assert!(after == before);
    }

    #[test]
    fn a_boost_turns_everything_down_first_so_nothing_clips() {
        let mut lab = Lab::new(Settings {
            equalizer: true,
            equalizer_mode: Equalizer::Manual,
            bands: vec![12.0, 0.0, 0.0, 0.0, 0.0],
            ..Settings::default()
        });
        let mut hum: Vec<Frame> = (0..RATE as usize)
            .map(|n| [(n as f32 * std::f32::consts::TAU * 60.0 / RATE as f32).sin() * 0.9; 2])
            .collect();
        lab.run(&mut hum);
        let peak = hum[RATE as usize / 2..]
            .iter()
            .map(|f| f[0].abs())
            .fold(0.0, f32::max);
        assert!((peak - 0.9).abs() < 0.05, "{peak}");
    }
}
