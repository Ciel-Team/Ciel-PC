//! Converts sound to another sample rate, such as 44,100 to 48,000.

use std::f64::consts::PI;

use crate::Frame;

/// How many nearby samples shape each new one.
const REACH: usize = 48;

pub struct Resampler {
    /// One new sample is made every `down` steps of `1 / up` of a sample.
    up: usize,
    down: usize,
    /// The weights of the nearby samples, for each of the `up` positions between two
    /// samples.
    weights: Vec<f32>,
    held: Vec<Frame>,
    /// Where the next new sample is, in steps from the first one held.
    at: usize,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        let shared = common_divisor(from, to);
        let (up, down) = ((to / shared) as usize, (from / shared) as usize);
        // When the rate goes down, frequencies the new rate cannot carry are removed.
        let cutoff = (up as f64 / down as f64).min(1.0) * 0.97;
        let middle = (REACH / 2 - 1) as f64;
        let mut weights = Vec::with_capacity(if up == down { 0 } else { up * REACH });
        for place in 0..weights.capacity() / REACH {
            let offset = place as f64 / up as f64;
            let weight = |n: usize| {
                let x = n as f64 - middle - offset;
                let sinc = match PI * x * cutoff {
                    0.0 => 1.0,
                    angle => angle.sin() / angle,
                };
                // A Blackman window, so cutting off the neighbours does not ring.
                let turn = 2.0 * PI * (x / REACH as f64);
                sinc * (0.42 + 0.5 * turn.cos() + 0.08 * (2.0 * turn).cos())
            };
            let row: Vec<f64> = (0..REACH).map(weight).collect();
            let sum: f64 = row.iter().sum();
            weights.extend(row.iter().map(|w| (w / sum) as f32));
        }
        Self {
            up,
            down,
            weights,
            held: vec![[0.0; 2]; REACH / 2 - 1],
            at: 0,
        }
    }

    pub fn push(&mut self, frames: &[Frame]) -> Vec<Frame> {
        if self.up == self.down {
            return frames.to_vec();
        }
        self.held.extend_from_slice(frames);
        let mut made = Vec::with_capacity(frames.len() * self.up / self.down + 1);
        while let Some(near) = self.held.get(self.at / self.up..self.at / self.up + REACH) {
            let place = self.at % self.up * REACH;
            let weights = &self.weights[place..place + REACH];
            let mut sum = [0.0; 2];
            for (frame, weight) in near.iter().zip(weights) {
                sum[0] += frame[0] * weight;
                sum[1] += frame[1] * weight;
            }
            made.push(sum);
            self.at += self.down;
        }
        let used = (self.at / self.up).min(self.held.len());
        self.held.drain(..used);
        self.at -= used * self.up;
        made
    }

    /// The last few samples, which were still waiting for neighbours.
    pub fn finish(&mut self) -> Vec<Frame> {
        match self.up == self.down {
            true => Vec::new(),
            false => self.push(&[[0.0; 2]; REACH / 2]),
        }
    }
}

fn common_divisor(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { common_divisor(b, a % b) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, seconds: f64) -> Vec<Frame> {
        let count = (f64::from(rate) * seconds) as usize;
        let sample = |n| (2.0 * PI * 1000.0 * n as f64 / f64::from(rate)).sin() as f32;
        (0..count).map(|n| [sample(n), -sample(n)]).collect()
    }

    #[test]
    fn a_tone_stays_the_same_tone() {
        for from in [44_100, 22_050, 32_000, 48_000, 96_000] {
            let mut resampler = Resampler::new(from, 48_000);
            let pieces = tone(from, 0.5);
            let mut made: Vec<Frame> = pieces
                .chunks(1024)
                .flat_map(|piece| resampler.push(piece))
                .collect();
            made.extend(resampler.finish());
            let wanted = tone(48_000, 0.5);
            assert!(made.len().abs_diff(wanted.len()) <= 2, "{from}");
            let inside = 200..wanted.len() - 200;
            for (ours, wanted) in made[inside.clone()].iter().zip(&wanted[inside]) {
                assert!((ours[0] - wanted[0]).abs() < 0.002, "{from}");
                assert!((ours[1] - wanted[1]).abs() < 0.002, "{from}");
            }
        }
    }
}
