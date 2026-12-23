//! The visualizer's data: how loud each pitch range is right now.

use std::{
    f64::consts::TAU,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use crate::{
    Frame, RATE,
    analysis::spectra::{Complex, fft},
};

pub const BARS: usize = 32;
/// Samples looked at together: about 21 ms.
const SIZE: usize = 1024;
/// The bars are spread between these pitches the way the ear hears them.
const LOWEST: f64 = 40.0;
const HIGHEST: f64 = 16_000.0;
/// The quietest level a bar still shows, in decibels below full.
const FLOOR: f64 = 60.0;

/// Written where sound is mixed, read where it is drawn. There is only one output.
static NOW: [AtomicU32; BARS] = [const { AtomicU32::new(0) }; BARS];

/// Each bar from 0 to 1, low pitches first.
pub fn levels() -> [f32; BARS] {
    std::array::from_fn(|i| f32::from_bits(NOW[i].load(Relaxed)))
}

pub(crate) struct Meter {
    held: [f32; SIZE],
    filled: usize,
}

impl Default for Meter {
    fn default() -> Self {
        Self {
            held: [0.0; SIZE],
            filled: 0,
        }
    }
}

impl Meter {
    pub fn hear(&mut self, frames: &[Frame]) {
        for frame in frames {
            self.held[self.filled] = (frame[0] + frame[1]) / 2.0;
            self.filled = (self.filled + 1) % SIZE;
            if self.filled == 0 {
                for (bar, level) in NOW.iter().zip(measure(&self.held)) {
                    bar.store(level.to_bits(), Relaxed);
                }
            }
        }
    }
}

fn measure(held: &[f32; SIZE]) -> [f32; BARS] {
    let mut values: [Complex; SIZE] = std::array::from_fn(|i| {
        let fade = 0.5 - 0.5 * (TAU * i as f64 / SIZE as f64).cos();
        Complex {
            re: f64::from(held[i]) * fade,
            im: 0.0,
        }
    });
    fft(&mut values);
    let edge = |bar: usize| {
        let pitch = LOWEST * (HIGHEST / LOWEST).powf(bar as f64 / BARS as f64);
        (pitch * SIZE as f64 / f64::from(RATE)) as usize
    };
    std::array::from_fn(|bar| {
        let low = edge(bar).max(1);
        let bins = &values[low..edge(bar + 1).max(low + 1)];
        let loudest = bins.iter().map(|bin| bin.size()).fold(0.0, f64::max);
        // A full-volume tone during the fade measures a quarter of the size.
        let decibels = 20.0 * (loudest * 4.0 / SIZE as f64).max(1e-6).log10();
        ((decibels + FLOOR) / FLOOR).clamp(0.0, 1.0) as f32
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_lights_its_own_bar() {
        let tone =
            std::array::from_fn(|n| (TAU * 1000.0 * n as f64 / f64::from(RATE)).sin() as f32);
        let bars = measure(&tone);
        let loudest = (0..BARS)
            .max_by(|a, b| bars[*a].total_cmp(&bars[*b]))
            .unwrap();
        // 1,000 Hz sits a little past half way, on a scale from 40 to 16,000.
        assert!((16..=18).contains(&loudest), "{loudest}");
        assert!(bars[loudest] > 0.9 && bars[2] < 0.3 && bars[30] < 0.3);
        assert_eq!(measure(&[0.0; SIZE]), [0.0; BARS]);
    }
}
