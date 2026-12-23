//! A backup beat finder for when the model cannot run: find where the energy rises, work
//! out the tempo, then follow the beats. Matches Ciel Android.
//
// Ported from Orchard (https://github.com/SFG5453/Orchard) by way of Ciel Android.
// Copyright (C) 2026 SFG545 (original Orchard implementation)
// Copyright (C) 2026 Kushagra Singh (BitChord adaptation)
// AGPL-3.0-or-later: combined into Ciel (GPL-3.0) per AGPLv3 section 13, and itself
// still governed by the AGPLv3. See LICENSE-AGPL in this folder.

use std::f64::consts::PI;

use super::spectra::{Complex, fft};

mod beats;
use beats::beat_grid;

const MAX_ENVELOPE_SECONDS: f64 = 1200.0;
const MAX_TEMPO_SEARCH_SECONDS: f64 = 180.0;
const LOW_BAND_HZ: f64 = 150.0;
const FRAME: usize = 512;
const HOP: usize = 128;
const PHASE_SEARCH_SECONDS: f64 = 30.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tempo {
    pub bpm: f64,
    pub beat_interval: f64,
    pub first_beat: f64,
    pub confidence: f64,
    pub beats: Vec<f64>,
    pub downbeats: Vec<f64>,
}

fn normalize(envelope: &mut [f64], frames_per_second: f64) {
    if envelope.is_empty() {
        return;
    }
    let radius = 2usize.max((frames_per_second * 0.35) as usize);
    let mut prefix = vec![0.0; envelope.len() + 1];
    for (i, value) in envelope.iter().enumerate() {
        prefix[i + 1] = prefix[i] + value;
    }
    for (i, value) in envelope.iter_mut().enumerate() {
        let left = i.saturating_sub(radius);
        let right = (prefix.len() - 1).min(i + radius + 1);
        let mean = (prefix[right] - prefix[left]) / (right - left).max(1) as f64;
        *value = (*value - mean * 1.08).max(0.0);
    }
    let peak = envelope.iter().copied().fold(f64::MIN, f64::max);
    if peak > 0.0 {
        for value in envelope.iter_mut() {
            *value = (*value / peak).sqrt();
        }
    }
}

/// Rises in energy, overall and below 150 Hz, 344 frames a second at 44.1 kHz.
fn onsets(samples: &[f32], rate: f64) -> (Vec<f64>, Vec<f64>) {
    let most = samples.len().min((rate * MAX_ENVELOPE_SECONDS) as usize);
    if most < FRAME {
        return (Vec::new(), Vec::new());
    }
    let count = 1 + (most - FRAME) / HOP;
    let low_bins = (FRAME / 2).min(2usize.max((LOW_BAND_HZ * FRAME as f64 / rate) as usize));
    let (mut full, mut low) = (vec![0.0; count], vec![0.0; count]);
    let mut previous = vec![0.0; FRAME / 2];
    let mut spectrum = vec![Complex::default(); FRAME];
    let window: Vec<f64> = (0..FRAME)
        .map(|i| 0.5 - 0.5 * (2.0 * PI * i as f64 / (FRAME - 1) as f64).cos())
        .collect();
    for frame in 0..count {
        let start = frame * HOP;
        for (i, value) in spectrum.iter_mut().enumerate() {
            *value = Complex {
                re: f64::from(samples[start + i]) * window[i],
                im: 0.0,
            };
        }
        fft(&mut spectrum);
        let (mut flux, mut low_flux) = (0.0, 0.0);
        for bin in 1..FRAME / 2 {
            let size = spectrum[bin].size().ln_1p();
            let rise = (size - previous[bin]).max(0.0);
            flux += rise;
            if bin < low_bins {
                low_flux += rise;
            }
            previous[bin] = size;
        }
        (full[frame], low[frame]) = (flux, low_flux);
    }
    let frames_per_second = rate / HOP as f64;
    normalize(&mut full, frames_per_second);
    normalize(&mut low, frames_per_second);
    (full, low)
}

fn correlation(values: &[f64], lag: i64, limit: usize) -> f64 {
    let length = limit.min(values.len());
    if lag <= 0 || lag as usize >= length {
        return 0.0;
    }
    let (mut cross, mut left_energy, mut right_energy) = (0.0, 0.0, 0.0);
    for i in lag as usize..length {
        let (left, right) = (values[i], values[i - lag as usize]);
        cross += left * right;
        left_energy += left * left;
        right_energy += right * right;
    }
    cross / (left_energy * right_energy).max(1e-12).sqrt()
}

fn sample(values: &[f64], position: f64) -> f64 {
    if position < 0.0 || position >= values.len() as f64 - 1.0 {
        return 0.0;
    }
    let left = position as usize;
    let fraction = position - left as f64;
    values[left] * (1.0 - fraction) + values[left + 1] * fraction
}

fn metrical_prior(bpm: f64) -> f64 {
    if bpm.is_nan() || bpm <= 0.0 {
        return 0.0;
    }
    let octaves = (bpm / 120.0).log2() / 0.7;
    (-0.5 * octaves * octaves).exp()
}

/// The peak of a curve through three points, at most half a step either way.
fn vertex(left: f64, centre: f64, right: f64) -> f64 {
    let denominator = left - 2.0 * centre + right;
    if denominator.abs() > 1e-9 {
        (0.5 * (left - right) / denominator).clamp(-0.5, 0.5)
    } else {
        0.0
    }
}

/// How well each beat length, in frames, fits the onsets.
struct Lags {
    shortest: i64,
    longest: i64,
    scores: Vec<f64>,
    best: i64,
    /// `best`, placed between frames.
    refined: f64,
}

fn strongest_lag(envelope: &[f64], frames_per_second: f64) -> Lags {
    let limit = envelope
        .len()
        .min((frames_per_second * MAX_TEMPO_SEARCH_SECONDS) as usize);
    let shortest = 2i64.max((frames_per_second * 60.0 / 200.0).floor() as i64);
    let longest = (frames_per_second * 60.0 / 70.0).ceil() as i64;
    let mut scores = vec![0.0; longest as usize + 1];
    let mut best = shortest;
    for lag in shortest..=longest {
        let bpm = frames_per_second * 60.0 / lag as f64;
        let prior = (-((bpm - 118.0) / 75.0).powi(2)).exp();
        scores[lag as usize] = correlation(envelope, lag, limit)
            + 0.42 * correlation(envelope, lag * 2, limit)
            + 0.08 * prior;
        if scores[lag as usize] > scores[best as usize] {
            best = lag;
        }
    }
    // Half or double the best tempo may be what a listener would tap.
    let (mut best_metrical, mut metrical_lag) = (-1.0, best);
    for ratio in [0.5, 1.0, 2.0] {
        let candidate = (best as f64 * ratio).round() as i64;
        if candidate < shortest || candidate > longest {
            continue;
        }
        let bpm = frames_per_second * 60.0 / candidate as f64;
        let score = correlation(envelope, candidate, limit) * metrical_prior(bpm);
        if score > best_metrical {
            (best_metrical, metrical_lag) = (score, candidate);
        }
    }
    let best = metrical_lag;
    let mut refined = best as f64;
    if best > shortest && best < longest {
        let [left, centre, right] = [-1, 0, 1].map(|d| correlation(envelope, best + d, limit));
        refined += vertex(left, centre, right);
    }
    Lags {
        shortest,
        longest,
        scores,
        best,
        refined,
    }
}

impl Lags {
    /// Confident when the fit is strong, on the beat, and well ahead of the next best.
    fn confidence(&self, phase_score: f64) -> f64 {
        let mut runner_up = 0.0f64;
        for lag in self.shortest..=self.longest {
            if (lag - self.best).abs() > 2 {
                runner_up = runner_up.max(self.scores[lag as usize]);
            }
        }
        let best = self.scores[self.best as usize];
        let separation = (best - runner_up) / best.max(0.05);
        (0.35 * best + 0.35 * phase_score + 0.3 * separation.max(0.0)).clamp(0.0, 1.0)
    }
}

/// Which of every four beats starts the bar: the one with the most bass.
fn downbeat_offset(beats: &[f64], envelope: &[f64], low: &[f64], frames_per_second: f64) -> usize {
    let (mut best_offset, mut best_score) = (0, -1.0);
    for offset in 0..4 {
        let (mut low_score, mut full_score, mut count) = (0.0, 0.0, 0);
        for beat in beats.iter().take(256).skip(offset).step_by(4) {
            low_score += sample(low, beat * frames_per_second);
            full_score += sample(envelope, beat * frames_per_second);
            count += 1;
        }
        let score = (low_score + 0.4 * full_score) / f64::from(1.max(count));
        if score > best_score {
            (best_score, best_offset) = (score, offset);
        }
    }
    best_offset
}

/// The tempo and beats of mono sound, or nothing when none is between 60 and 220 BPM.
pub fn tempo(samples: &[f32], rate: f64, duration: f64, audible_start: f64) -> Option<Tempo> {
    let (envelope, low) = onsets(samples, rate);
    if envelope.len() < 64 {
        return None;
    }
    let frames_per_second = rate / HOP as f64;
    let lags = strongest_lag(&envelope, frames_per_second);
    let grid = beat_grid(
        &envelope,
        lags.refined,
        frames_per_second,
        duration,
        audible_start,
    );
    let bpm = frames_per_second * 60.0 / grid.lag;
    if !bpm.is_finite() || !(60.0..=220.0).contains(&bpm) {
        return None;
    }
    let mut beats: Vec<f64> = grid
        .beats
        .iter()
        .map(|frame| frame / frames_per_second)
        .collect();
    let offset = downbeat_offset(&beats, &envelope, &low, frames_per_second);
    // Each frame counts at its middle.
    let centre = FRAME as f64 / (2.0 * rate);
    for beat in &mut beats {
        *beat += centre;
    }
    let downbeats = beats.iter().skip(offset).step_by(4).copied().collect();
    Some(Tempo {
        bpm,
        beat_interval: 60.0 / bpm,
        first_beat: grid.first_beat + centre,
        confidence: lags.confidence(grid.phase_score),
        beats,
        downbeats,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Clicks at 120 BPM for half a minute.
    fn clicks(bpm: f64) -> Vec<f32> {
        let rate = 44100.0;
        let every = (rate * 60.0 / bpm) as usize;
        (0..(rate * 30.0) as usize)
            .map(|i| {
                let since = i % every;
                if since < 400 {
                    ((since as f32) * 0.3).sin() * (1.0 - since as f32 / 400.0)
                } else {
                    0.0
                }
            })
            .collect()
    }

    #[test]
    fn finds_the_beat_of_clicks() {
        for bpm in [100.0, 120.0, 128.0] {
            let found = tempo(&clicks(bpm), 44100.0, 30.0, 0.0).unwrap();
            assert!((found.bpm - bpm).abs() < 1.0, "{bpm}: {}", found.bpm);
            assert!(
                found.beats.len() > 40 && found.confidence > 0.3,
                "{found:?}"
            );
            let gap = found.beats[10] - found.beats[9];
            assert!((gap - 60.0 / bpm).abs() < 0.01);
        }
    }
}
