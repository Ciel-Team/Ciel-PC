//! Whether a song sounds made by an AI music generator. A generator's decoder leaves evenly
//! spaced peaks in the spectrum; this measures them (a "fakeprint") and weighs them with a
//! small linear model. Ported from Ciel's Qt app (SFG545, AGPL-3.0). The weights are
//! Matěj Štágl's, MIT licensed: assets/fakeprint.LICENSE.

use std::f64::consts::PI;

use rustfft::{FftPlanner, num_complex::Complex};

use crate::{Frame, RATE};

/// A song at or above this is marked.
pub const THRESHOLD: f32 = 0.9;

/// The rate the model was trained at.
const MODEL_RATE: usize = 16_000;
const DOWN: usize = RATE as usize / MODEL_RATE;
const FFT: usize = 8192;
const HOP: usize = FFT / 4;
/// The bins looked at: 1 to 8 kHz.
const LOW: usize = 512;
const HIGH: usize = 4096;
const BINS: usize = HIGH - LOW + 1;
/// The model never looks past this much of a song.
pub const SECONDS: u32 = 300;
const MOST: usize = SECONDS as usize * MODEL_RATE;
const WEIGHTS: &[u8] = include_bytes!("../assets/fakeprint.f32");

/// The chance that this sound, at [`RATE`], is generated, from 0 to 1. None under ten
/// seconds, which is too little to tell.
pub fn probability(sound: &[Frame]) -> Option<f32> {
    let mono = at_model_rate(sound);
    (mono.len() >= 10 * MODEL_RATE).then(|| 1.0 / (1.0 + (-logit(&mono)).exp()))
}

fn logit(mono: &[f32]) -> f32 {
    let (four, _) = WEIGHTS.as_chunks::<4>();
    let weights: Vec<f32> = four.iter().map(|b| f32::from_le_bytes(*b)).collect();
    let print = fakeprint(&mean_db(mono));
    weights[0]
        + print
            .iter()
            .zip(&weights[1..])
            .map(|(a, b)| a * b)
            .sum::<f32>()
}

/// Mono at the model's rate, filtered as torchaudio's resampler does it (Hann-windowed
/// sinc, width 6, roll-off 0.99), which is what the model learned from.
fn at_model_rate(sound: &[Frame]) -> Vec<f32> {
    const REACH: f64 = 6.0;
    let base = 0.99;
    let width = (REACH * DOWN as f64 / base).ceil() as usize;
    let kernel: Vec<f32> = (0..2 * width + DOWN)
        .map(|tap| {
            let index = (tap as f64 - width as f64) / DOWN as f64;
            let t = (index * base).clamp(-REACH, REACH);
            let window = (t * PI / REACH / 2.0).cos().powi(2);
            let angle = t * PI;
            let sinc = if angle == 0.0 {
                1.0
            } else {
                angle.sin() / angle
            };
            (sinc * window * base / DOWN as f64) as f32
        })
        .collect();
    let mut mono = vec![0.0; width];
    let heard = sound.iter().take((MOST + width) * DOWN);
    mono.extend(heard.map(|[left, right]| {
        let value = (left + right) / 2.0;
        if value.is_finite() { value } else { 0.0 }
    }));
    mono.windows(kernel.len())
        .step_by(DOWN)
        .take(MOST)
        .map(|near| near.iter().zip(&kernel).map(|(a, b)| a * b).sum())
        .collect()
}

/// The average loudness of each bin over the whole song, in decibels.
fn mean_db(mono: &[f32]) -> Vec<f32> {
    let fft = FftPlanner::new().plan_fft_forward(FFT);
    let window: Vec<f32> = (0..FFT)
        .map(|i| (0.5 - 0.5 * (2.0 * PI * i as f64 / FFT as f64).cos()) as f32)
        .collect();
    let last = mono.len() as isize - 1;
    // The ends are mirrored, so the first and last frames are full.
    let at = |index: isize| {
        let index = index.abs();
        let index = if index > last {
            2 * last - index
        } else {
            index
        };
        mono[index.clamp(0, last) as usize]
    };
    let frames = 1 + mono.len() / HOP;
    let mut sums = vec![0.0_f64; BINS];
    let mut frame = vec![Complex::default(); FFT];
    for number in 0..frames {
        let start = (number * HOP) as isize - (FFT / 2) as isize;
        for (i, (place, shape)) in frame.iter_mut().zip(&window).enumerate() {
            *place = Complex::new(at(start + i as isize) * shape, 0.0);
        }
        fft.process(&mut frame);
        for (sum, bin) in sums.iter_mut().zip(&frame[LOW..=HIGH]) {
            *sum += 10.0 * f64::from(bin.norm_sqr().clamp(1e-10, 1e6)).log10();
        }
    }
    sums.iter()
        .map(|sum| (sum / frames as f64) as f32)
        .collect()
}

/// How far each bin stands above its quietest neighbours, scaled so the tallest is 1.
fn fakeprint(spectrum: &[f32]) -> Vec<f32> {
    let end = spectrum.len() as isize - 1;
    let mut residue: Vec<f32> = (0..=end)
        .map(|i| {
            let near = (i - 5..i + 5).map(|j| spectrum[j.clamp(0, end) as usize]);
            let floor = near.fold(f32::INFINITY, f32::min).max(-45.0);
            (spectrum[i as usize] - floor).clamp(0.0, 5.0)
        })
        .collect();
    let peak = residue.iter().copied().fold(0.0, f32::max) + 1e-6;
    residue.iter_mut().for_each(|value| *value /= peak);
    residue
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same made-up 20 seconds were fed to the C++ this is ported from, which said
    /// -9.618263.
    #[test]
    fn it_scores_a_sound_as_the_original_does() {
        let mut state = 1_u32;
        let sound: Vec<Frame> = (0..20 * RATE)
            .map(|i| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (state >> 8) as f32 / 16_777_216.0 - 0.5;
                let turn = |hz: f64| (std::f64::consts::TAU * hz * f64::from(i) / 48_000.0).sin();
                let tones = (0.2 * turn(3000.0) + 0.1 * turn(5000.0)) as f32;
                [0.1 * noise + tones; 2]
            })
            .collect();
        let said = logit(&at_model_rate(&sound));
        assert!((said + 9.618263).abs() < 0.01, "{said}");
        assert!(probability(&sound[..RATE as usize]).is_none());
    }
}
