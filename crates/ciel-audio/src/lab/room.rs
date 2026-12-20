//! Room reverb. 2.x feeds a click through eight echoes and four smearing steps, records
//! the result and plays the song through that recording. The network is fixed while a
//! setting holds still, so running the song through it directly sounds the same, minus
//! the end 2.x cut off after 1.2 to 7 seconds, and costs far less.

use super::{
    Settings,
    filters::{Delay, Filter, Glide, Shape},
};
use crate::{Frame, RATE};

const COMBS: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const SMEARS: [usize; 4] = [556, 441, 341, 225];
/// The right side's echoes are this much longer, so the two sides differ.
const SPREAD: usize = 23;
/// The size of 2.x's click.
const CLICK: f32 = 0.03;
const SMOOTH: f32 = 0.025;
/// Taken from 2.x: room size and damping become feedback and damping like this.
fn feedback(size: f32) -> f32 {
    0.7 + 0.28 * size
}

fn damping(damping: f32) -> f32 {
    0.4 * damping
}

fn line(tuning: usize, spread: usize) -> Vec<f32> {
    let length = ((tuning + spread) as f32 * RATE as f32 / 44_100.0).round();
    vec![0.0; (length as usize).max(1)]
}

/// One side's echoes, as `roomResponse` renders them.
#[derive(Clone)]
struct Side {
    spread: usize,
    combs: Vec<(Vec<f32>, f32)>,
    smears: Vec<Vec<f32>>,
    at: usize,
}

impl Side {
    fn new(spread: usize) -> Self {
        Self {
            spread,
            combs: COMBS.iter().map(|&t| (line(t, spread), 0.0)).collect(),
            smears: SMEARS.iter().map(|&t| line(t, spread)).collect(),
            at: 0,
        }
    }

    fn run(&mut self, x: f32, feedback: f32, damp: f32) -> f32 {
        let at = self.at;
        let mut sum = 0.0;
        for (line, store) in &mut self.combs {
            let i = at % line.len();
            let value = line[i];
            *store = value * (1.0 - damp) + *store * damp;
            line[i] = x * CLICK + *store * feedback;
            sum += value;
        }
        for line in &mut self.smears {
            let i = at % line.len();
            let held = line[i];
            line[i] = sum + held * 0.5;
            sum = held - sum;
        }
        self.at = at.wrapping_add(1);
        sum
    }
}

pub struct Room {
    sides: [Side; 2],
    pre_delay: Delay,
    low_cut: Filter,
    low_cut_shape: Shape,
    dry: Glide,
    wet: Glide,
    delay: Glide,
    cut: Glide,
    width: Glide,
    feedback: f32,
    damp: f32,
    /// Silent since it was last emptied.
    empty: bool,
}

impl Room {
    pub fn new(settings: &Settings) -> Self {
        let mut room = Self {
            sides: [Side::new(0), Side::new(SPREAD)],
            pre_delay: Delay::new(0.15),
            low_cut: Filter::default(),
            low_cut_shape: Shape::FLAT,
            dry: Glide::new(1.0, SMOOTH),
            wet: Glide::new(0.0, SMOOTH),
            delay: Glide::new(0.012, SMOOTH),
            cut: Glide::new(180.0, SMOOTH),
            width: Glide::new(1.0, SMOOTH),
            feedback: 0.0,
            damp: 0.0,
            empty: true,
        };
        room.set(settings);
        room
    }

    pub fn set(&mut self, s: &Settings) {
        let mix = if s.reverb { s.reverb_mix } else { 0.0 };
        self.dry.goal = 1.0 - mix + mix * s.reverb_dry;
        self.wet.goal = mix * s.reverb_wet * 3.0;
        self.delay.goal = s.reverb_pre_delay / 1000.0;
        self.cut.goal = s.reverb_low_cut;
        self.width.goal = s.reverb_width;
        self.feedback = feedback(s.reverb_room_size);
        self.damp = damping(s.reverb_damping);
    }

    /// Once a block, where the browser too works out its filters.
    pub fn block(&mut self, frames: usize) {
        let cut = self.cut.skip(frames);
        self.low_cut_shape = Shape::highpass(cut, 0.707);
    }

    pub fn run(&mut self, [left, right]: Frame) -> Frame {
        let (dry, wet) = (self.dry.next(), self.wet.next());
        let delay = self.delay.next();
        let width = self.width.next();
        if wet < 1e-5 && self.wet.goal == 0.0 {
            if !self.empty {
                self.sides
                    .iter_mut()
                    .for_each(|side| *side = Side::new(side.spread));
                self.pre_delay.clear();
                self.low_cut = Filter::default();
                self.empty = true;
            }
            return [left * dry, right * dry];
        }
        self.empty = false;
        // The browser makes one channel out of two by taking their average.
        let mono = self.pre_delay.run((left + right) / 2.0, delay);
        let mono = self.low_cut.run(&self.low_cut_shape, mono);
        let echo = [0, 1].map(|i| {
            let (feedback, damp) = (self.feedback, self.damp);
            self.sides[i].run(mono, feedback, damp)
        });
        let (same, cross) = ((1.0 + width) / 2.0, (1.0 - width) / 2.0);
        [
            left * dry + wet * (echo[0] * same + echo[1] * cross),
            right * dry + wet * (echo[1] * same + echo[0] * cross),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2.x's `roomResponse`, word for word.
    fn response(size: f32, damping_: f32, spread: usize, length: usize) -> Vec<f32> {
        let (feedback, damp) = (feedback(size), damping(damping_));
        let mut result = vec![0.0f32; length];
        for tuning in COMBS {
            let mut line = line(tuning, spread);
            let (mut index, mut store) = (0, 0.0);
            for (i, out) in result.iter_mut().enumerate() {
                let value = line[index];
                store = value * (1.0 - damp) + store * damp;
                line[index] = if i == 0 { 0.03 } else { 0.0 } + store * feedback;
                *out += value;
                index = (index + 1) % line.len();
            }
        }
        for tuning in SMEARS {
            let mut line = line(tuning, spread);
            let mut index = 0;
            for out in &mut result {
                let (input, held) = (*out, line[index]);
                line[index] = input + held * 0.5;
                *out = held - input;
                index = (index + 1) % line.len();
            }
        }
        result
    }

    #[test]
    fn sounds_as_2x_recorded_room() {
        let length = 6000;
        let sound: Vec<f32> = (0..length)
            .map(|n| ((n * 7919) % 101) as f32 / 50.0 - 1.0)
            .collect();
        for spread in [0, SPREAD] {
            let mut side = Side::new(spread);
            let live: Vec<f32> = sound
                .iter()
                .map(|&x| side.run(x, feedback(0.6), damping(0.4)))
                .collect();
            let recorded = response(0.6, 0.4, spread, length);
            for n in (0..length).step_by(97) {
                let heard: f32 = (0..=n).map(|k| sound[k] * recorded[n - k]).sum();
                assert!((heard - live[n]).abs() < 1e-3, "{n}: {heard} {}", live[n]);
            }
        }
    }
}
