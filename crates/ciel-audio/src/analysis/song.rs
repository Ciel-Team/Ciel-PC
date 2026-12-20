//! What a whole song is like, Ciel Android's `audio_analysis.cpp`: where its sound starts
//! and ends, its loudness, key, energy, the voice in it, its phrases and where to mix.
//
// Ported from Orchard (https://github.com/SFG5453/Orchard) by way of Ciel Android.
// Copyright (C) 2026 SFG545 (original Orchard implementation)
// Copyright (C) 2026 Kushagra Singh (BitChord adaptation)
// AGPL-3.0-or-later: combined into Ciel (GPL-3.0) per AGPLv3 section 13, and itself
// still governed by the AGPLv3. See LICENSE-AGPL in this folder.

mod envelope;
mod key;
mod structure;

use serde::Serialize;

use super::tempo::tempo;
use envelope::{WINDOW_SECONDS, envelope, mix_out_time, percentile, to_db};
use key::key_and_timbre;
use structure::structure;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Point {
    pub time: f64,
    pub energy: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Phrase {
    pub start: f64,
    pub end: f64,
    pub kind: &'static str,
    pub confidence: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Cue {
    pub time: f64,
    pub score: f64,
    pub kind: &'static str,
}

/// Every number Android's analyser gives, under its names.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Song {
    pub duration: f64,
    pub bpm: f64,
    pub beat_interval: f64,
    pub first_beat: f64,
    pub beat_confidence: f64,
    pub beats: Vec<f64>,
    pub downbeats: Vec<f64>,
    pub phrase_boundaries: Vec<f64>,
    pub phrases: Vec<Phrase>,
    pub key: String,
    pub key_confidence: f64,
    pub chroma: Vec<f64>,
    pub audible_start_time: f64,
    pub pickup_time: f64,
    pub pickup_confidence: f64,
    pub mix_in_time: f64,
    pub mix_in_confidence: f64,
    pub intro_end_time: f64,
    pub outro_start_time: f64,
    pub content_end_time: f64,
    pub mix_out_time: f64,
    pub loudness_lufs: f64,
    pub peak_dbfs: f64,
    pub dynamic_range_db: f64,
    pub energy_curve: Vec<Point>,
    pub low_energy_curve: Vec<Point>,
    pub mid_energy_curve: Vec<Point>,
    pub high_energy_curve: Vec<Point>,
    pub vocal_activity_mask: Vec<f64>,
    pub mix_in_candidates: Vec<Cue>,
    pub mix_out_candidates: Vec<Cue>,
    pub vocal_probability: f64,
}

impl Default for Song {
    fn default() -> Self {
        Self {
            duration: 0.0,
            bpm: 0.0,
            beat_interval: 0.0,
            first_beat: 0.0,
            beat_confidence: 0.0,
            beats: Vec::new(),
            downbeats: Vec::new(),
            phrase_boundaries: Vec::new(),
            phrases: Vec::new(),
            key: String::new(),
            key_confidence: 0.0,
            chroma: Vec::new(),
            audible_start_time: 0.0,
            pickup_time: 0.0,
            pickup_confidence: 0.0,
            mix_in_time: 0.0,
            mix_in_confidence: 0.0,
            intro_end_time: 0.0,
            outro_start_time: 0.0,
            content_end_time: 0.0,
            mix_out_time: 0.0,
            loudness_lufs: -70.0,
            peak_dbfs: -70.0,
            dynamic_range_db: 0.0,
            energy_curve: Vec::new(),
            low_energy_curve: Vec::new(),
            mid_energy_curve: Vec::new(),
            high_energy_curve: Vec::new(),
            vocal_activity_mask: Vec::new(),
            mix_in_candidates: Vec::new(),
            mix_out_candidates: Vec::new(),
            vocal_probability: 0.0,
        }
    }
}

/// The point of `frames` nearest in time to `time`, moving on from `cursor`.
fn nearest(frames: &[Point], cursor: &mut usize, time: f64) {
    while *cursor + 1 < frames.len()
        && (frames[*cursor + 1].time - time).abs() < (frames[*cursor].time - time).abs()
    {
        *cursor += 1;
    }
}

/// Mono sound at any rate; `duration` 0 counts it from the samples.
pub fn analyse(samples: &[f32], rate: f64, duration: f64) -> Song {
    let mut song = Song {
        duration: if duration > 0.0 {
            duration
        } else {
            samples.len() as f64 / rate
        },
        ..Song::default()
    };
    if samples.is_empty() || rate < 1000.0 || song.duration <= 0.0 {
        return song;
    }
    let envelope = envelope(samples, rate, song.duration);
    song.audible_start_time = envelope.audible_start;
    song.pickup_time = envelope.audible_start;
    song.pickup_confidence = envelope.pickup_confidence;
    song.content_end_time = envelope.content_end;
    song.mix_out_time = mix_out_time(samples, rate, song.duration, &envelope);
    if let Some(found) = tempo(samples, rate, song.duration, envelope.audible_start) {
        song.bpm = found.bpm;
        song.beat_interval = found.beat_interval;
        song.first_beat = found.first_beat;
        song.beat_confidence = found.confidence;
        song.beats = found.beats;
        song.downbeats = found.downbeats;
    }
    let from = samples.len().min((envelope.audible_start * rate) as usize);
    let to = samples.len().min((envelope.content_end * rate) as usize);
    let content = &samples[from..to.max(from)];
    let square_sum: f64 = content.iter().map(|s| f64::from(s * s)).sum();
    let peak = content
        .iter()
        .map(|s| f64::from(*s).abs())
        .fold(0.0, f64::max);
    let rms = (square_sum / content.len().max(1) as f64).sqrt();
    song.loudness_lufs = (to_db(rms) - 0.691).max(-70.0);
    song.peak_dbfs = to_db(peak);
    let range =
        to_db(percentile(&envelope.levels, 0.95)) - to_db(percentile(&envelope.levels, 0.2));
    song.dynamic_range_db = range.clamp(0.0, 70.0);
    let stride = 1usize.max(envelope.levels.len().div_ceil(240));
    for (index, level) in envelope.levels.iter().enumerate().step_by(stride) {
        let time = index as f64 * WINDOW_SECONDS;
        let norm = (level / envelope.reference.max(1e-6)).clamp(0.0, 1.5);
        song.energy_curve.push(Point { time, energy: norm });
        song.mid_energy_curve.push(Point { time, energy: norm });
        song.high_energy_curve.push(Point {
            time,
            energy: norm * 0.7,
        });
    }
    let (low_frames, vocal_frames) = key_and_timbre(
        samples,
        rate,
        envelope.audible_start,
        envelope.content_end,
        &mut song,
    );
    let low_values: Vec<f64> = low_frames.iter().map(|f| f.energy).collect();
    let low_reference = percentile(&low_values, 0.85);
    let (mut low_cursor, mut vocal_cursor) = (0, 0);
    for point in &song.energy_curve {
        nearest(&low_frames, &mut low_cursor, point.time);
        let energy = if low_frames.is_empty() || point.energy <= 0.1 || low_reference <= 1e-9 {
            0.0
        } else {
            (low_frames[low_cursor].energy / low_reference).clamp(0.0, 1.5)
        };
        song.low_energy_curve.push(Point {
            time: point.time,
            energy,
        });
        nearest(&vocal_frames, &mut vocal_cursor, point.time);
        let probability = vocal_frames
            .get(vocal_cursor)
            .map_or(song.vocal_probability, |f| f.energy);
        let heard = if point.energy > 0.25 { 1.0 } else { 0.3 };
        song.vocal_activity_mask
            .push((probability * heard).clamp(0.0, 1.0));
    }
    structure(&envelope, &mut song);
    song
}

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;

    use super::*;

    #[test]
    fn a_chord_with_a_beat_shows_its_notes_and_tempo() {
        let rate = 44100.0;
        let samples: Vec<f32> = (0..(rate * 40.0) as usize)
            .map(|i| {
                let t = i as f64 / rate;
                let chord: f64 = [261.63, 329.63, 392.0]
                    .iter()
                    .map(|f| (2.0 * PI * f * t).sin())
                    .sum();
                let beat = if (t * 2.0).fract() < 0.05 { 1.0 } else { 0.4 };
                (0.2 * chord * beat) as f32
            })
            .collect();
        let song = analyse(&samples, rate, 0.0);
        let mut loudest: Vec<usize> = (0..12).collect();
        loudest.sort_by(|a, b| song.chroma[*b].total_cmp(&song.chroma[*a]));
        loudest.truncate(3);
        loudest.sort_unstable();
        assert_eq!(loudest, [0, 4, 7], "{:?}", song.chroma);
        assert!(!song.key.is_empty());
        assert!((song.bpm - 120.0).abs() < 1.5, "{}", song.bpm);
        assert!(song.phrases.len() >= 2 && !song.mix_out_candidates.is_empty());
        assert!((song.duration - 40.0).abs() < 1e-9);
    }
}
