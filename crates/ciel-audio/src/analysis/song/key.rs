//! A song's key, and how much of it is voice.
//
// Ported from Orchard (https://github.com/SFG5453/Orchard) by way of Ciel Android.
// Copyright (C) 2026 SFG545 (original Orchard implementation)
// Copyright (C) 2026 Kushagra Singh (BitChord adaptation)
// AGPL-3.0-or-later: combined into Ciel (GPL-3.0) per AGPLv3 section 13, and itself
// still governed by the AGPLv3. See LICENSE-AGPL in this folder.

use std::f64::consts::PI;

use super::{Point, Song};
use crate::analysis::spectra::{Complex, fft};

fn vocal_probability(low: f64, vocal: f64, high: f64, flatness: f64) -> f64 {
    let total = (low + vocal + high).max(1e-12);
    let score = -2.4 + 5.2 * (vocal / total) - 0.8 * (low / total) + 0.6 * flatness;
    (1.0 / (1.0 + (-score).exp())).clamp(0.0, 1.0)
}

const MAJOR: [f64; 12] = [
    6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
];
const MINOR: [f64; 12] = [
    6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
];
const NAMES: [&str; 12] = [
    "C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B",
];

/// The key from a pitch-class profile, and per-frame bass and voice for the curves.
pub(super) fn key_and_timbre(
    samples: &[f32],
    rate: f64,
    from: f64,
    to: f64,
    song: &mut Song,
) -> (Vec<Point>, Vec<Point>) {
    const FRAME: usize = 4096;
    let hop = FRAME.max((rate * 0.65) as usize);
    let first = samples.len().min((from * rate) as usize);
    let last = samples.len().min((to * rate) as usize);
    let mut chroma = [0.0f64; 12];
    let mut spectrum = vec![Complex::default(); FRAME];
    let (mut chroma_weight, mut low_energy, mut vocal_energy, mut high_energy) =
        (0.0, 0.0, 0.0, 0.0);
    let (mut flatness_total, mut accepted) = (0.0, 0usize);
    let (mut low_frames, mut vocal_frames) = (Vec::new(), Vec::new());
    let mut start = first;
    while start + FRAME <= last {
        let mut square_sum = 0.0;
        for (i, value) in spectrum.iter_mut().enumerate() {
            let sample = f64::from(samples[start + i]);
            square_sum += sample * sample;
            let window = 0.5 - 0.5 * (2.0 * PI * i as f64 / (FRAME - 1) as f64).cos();
            *value = Complex {
                re: sample * window,
                im: 0.0,
            };
        }
        let rms = (square_sum / FRAME as f64).sqrt();
        if rms < 0.0025 {
            start += hop;
            continue;
        }
        fft(&mut spectrum);
        let (mut frame_chroma, mut log_sum, mut arithmetic_sum, mut flat_bins) =
            (0.0, 0.0, 0.0, 0usize);
        let (mut frame_low, mut frame_vocal, mut frame_high) = (0.0, 0.0, 0.0);
        for (bin, value) in spectrum.iter().enumerate().take(FRAME / 2).skip(1) {
            let frequency = bin as f64 * rate / FRAME as f64;
            if !(45.0..=5000f64.min(rate * 0.48)).contains(&frequency) {
                continue;
            }
            let power = value.re * value.re + value.im * value.im;
            let heard = power.ln_1p();
            if frequency < 250.0 {
                frame_low += heard;
            } else if frequency <= 4000.0 {
                frame_vocal += heard;
                log_sum += power.max(1e-12).ln();
                arithmetic_sum += power;
                flat_bins += 1;
            } else {
                frame_high += heard;
            }
            let midi = (69.0 + 12.0 * (frequency / 440.0).log2()).round() as i64;
            chroma[midi.rem_euclid(12) as usize] += power.ln_1p() * rms;
            frame_chroma += power.ln_1p();
        }
        let flatness = if flat_bins > 0 && arithmetic_sum > 0.0 {
            (log_sum / flat_bins as f64).exp() / (arithmetic_sum / flat_bins as f64)
        } else {
            0.0
        };
        flatness_total += flatness;
        low_energy += frame_low;
        vocal_energy += frame_vocal;
        high_energy += frame_high;
        let time = (start as f64 + FRAME as f64 / 2.0) / rate;
        low_frames.push(Point {
            time,
            energy: frame_low,
        });
        vocal_frames.push(Point {
            time,
            energy: vocal_probability(frame_low, frame_vocal, frame_high, flatness),
        });
        chroma_weight += (frame_chroma * rms).max(1e-9);
        accepted += 1;
        start += hop;
    }
    let sum: f64 = chroma.iter().sum();
    song.chroma = chroma
        .iter()
        .map(|c| if sum > 0.0 { c / sum } else { *c })
        .collect();
    let mut candidates: Vec<(f64, String)> = (0..12)
        .flat_map(|root| {
            let score = |profile: &[f64; 12]| {
                (0..12)
                    .map(|pitch| song.chroma[pitch] * profile[(pitch + 12 - root) % 12])
                    .sum::<f64>()
            };
            [
                (score(&MAJOR), format!("{} major", NAMES[root])),
                (score(&MINOR), format!("{} minor", NAMES[root])),
            ]
        })
        .collect();
    // Highest first; equal scores by name, highest first, as `std::greater` on pairs.
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    if chroma_weight > 0.0 {
        song.key.clone_from(&candidates[0].1);
        let gap = (candidates[0].0 - candidates[1].0) / candidates[0].0.max(0.01) * 4.0;
        song.key_confidence = gap.clamp(0.0, 1.0);
    }
    let flatness = flatness_total / accepted.max(1) as f64;
    song.vocal_probability = vocal_probability(low_energy, vocal_energy, high_energy, flatness);
    (low_frames, vocal_frames)
}
