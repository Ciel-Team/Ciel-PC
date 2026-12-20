//! What a whole song is like, Ciel Android's `audio_analysis.cpp`: where its sound starts
//! and ends, its loudness, key, energy, the voice in it, its phrases and where to mix.
//
// Ported from Orchard (https://github.com/SFG5453/Orchard) by way of Ciel Android.
// Copyright (C) 2026 SFG545 (original Orchard implementation)
// Copyright (C) 2026 Kushagra Singh (BitChord adaptation)
// AGPL-3.0-or-later: combined into Ciel (GPL-3.0) per AGPLv3 section 13, and itself
// still governed by the AGPLv3. See LICENSE-AGPL in this folder.

use std::f64::consts::PI;

use serde::Serialize;

use super::{
    spectra::{Complex, fft},
    tempo::tempo,
};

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

const WINDOW_SECONDS: f64 = 0.25;

struct Envelope {
    noise_floor: f64,
    reference: f64,
    threshold: f64,
    audible_start: f64,
    pickup_confidence: f64,
    content_end: f64,
    levels: Vec<f64>,
}

fn to_db(value: f64) -> f64 {
    if value > 1e-9 {
        20.0 * value.log10()
    } else {
        -70.0
    }
}

fn percentile(values: &[f64], ratio: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut values = values.to_vec();
    let index = (ratio.clamp(0.0, 1.0) * (values.len() - 1) as f64) as usize;
    *values.select_nth_unstable_by(index, f64::total_cmp).1
}

fn average(values: &[f64], start: usize, end: usize) -> f64 {
    let start = start.min(values.len());
    let end = end.max(start).min(values.len());
    if start == end {
        return 0.0;
    }
    values[start..end].iter().sum::<f64>() / (end - start) as f64
}

/// Root-mean-square levels over windows. The squares are single precision, as there.
fn levels(samples: &[f32], size: usize) -> Vec<f64> {
    samples
        .chunks(size)
        .map(|chunk| {
            let sum: f64 = chunk.iter().map(|s| f64::from(s * s)).sum();
            (sum / chunk.len().max(1) as f64).sqrt()
        })
        .collect()
}

fn has_material_recovery(
    levels: &[f64],
    start: usize,
    sustain: usize,
    reference: f64,
    quiet: f64,
) -> bool {
    if reference <= 0.0 || quiet >= reference * 0.38 {
        return false;
    }
    let threshold = (reference * 0.72).max(quiet * 1.8);
    (start..=levels.len().saturating_sub(sustain))
        .filter(|i| i + sustain <= levels.len())
        .any(|i| average(levels, i, i + sustain) >= threshold)
}

fn has_quiet_then_recovery(levels: &[f64], start: usize, sustain: usize, reference: f64) -> bool {
    if reference <= 0.0 {
        return false;
    }
    let mut found_quiet = false;
    let mut i = start;
    while i + sustain <= levels.len() {
        let level = average(levels, i, i + sustain);
        if level < reference * 0.38 {
            found_quiet = true;
        } else if found_quiet && level >= reference * 0.72 {
            return true;
        }
        i += 1;
    }
    false
}

fn envelope(samples: &[f32], rate: f64, duration: f64) -> Envelope {
    let levels = levels(samples, 1usize.max((rate * WINDOW_SECONDS) as usize));
    let mut result = Envelope {
        noise_floor: 0.0,
        reference: 0.0,
        threshold: 0.0,
        audible_start: 0.0,
        pickup_confidence: 0.0,
        content_end: 0.0,
        levels,
    };
    if result.levels.is_empty() {
        return result;
    }
    let levels = &result.levels;
    result.noise_floor = percentile(levels, 0.05);
    result.reference = percentile(levels, 0.85);
    result.threshold = 0.0025f64
        .max((result.noise_floor * 2.6).min(result.reference * 0.28))
        .max(result.reference * 0.1);
    let sustain = 4usize.max((1.5 / WINDOW_SECONDS).round() as usize);
    let mut index = 0;
    while index + sustain <= levels.len() {
        let run = &levels[index..index + sustain];
        let active = run.iter().filter(|l| **l >= result.threshold).count();
        let peak = run.iter().copied().fold(0.0, f64::max);
        if active >= sustain * 2 / 3 && peak >= result.threshold * 1.45 {
            result.audible_start = (index as f64 * WINDOW_SECONDS - 0.1).max(0.0);
            let local = average(levels, index, index + sustain);
            let span = (result.reference - result.noise_floor).max(1e-6);
            result.pickup_confidence = ((local - result.noise_floor) / span).clamp(0.0, 1.0);
            break;
        }
        index += 1;
    }
    result.content_end = duration;
    let silence = 0.0015f64.max((result.threshold * 0.25).min(result.reference * 0.04));
    let mut quiet_start = levels.len();
    while quiet_start > 0 && levels[quiet_start - 1] < silence {
        quiet_start -= 1;
    }
    if duration - quiet_start as f64 * WINDOW_SECONDS >= 0.35 {
        result.content_end = (quiet_start as f64 * WINDOW_SECONDS).max(0.0);
    } else {
        let mut end = levels.len();
        while end > sustain {
            let start = end - sustain;
            let active = levels[start..end]
                .iter()
                .filter(|l| **l >= result.threshold)
                .count();
            if active >= sustain / 2 && average(levels, start, end) >= result.threshold * 0.85 {
                result.content_end = duration.min(end as f64 * WINDOW_SECONDS);
                break;
            }
            end -= 1;
        }
    }
    result
}

/// Where the song drops away before a last gap of silence: the energy cliff.
fn mix_out_time(samples: &[f32], rate: f64, duration: f64, envelope: &Envelope) -> f64 {
    const WINDOW: f64 = 0.05;
    let levels = levels(samples, 1usize.max((rate * WINDOW) as usize));
    if levels.is_empty() {
        return envelope.content_end;
    }
    let silence = 0.0015f64.max((envelope.threshold * 0.25).min(envelope.reference * 0.04));
    let search_start = levels.len().min((duration * 0.55 / WINDOW) as usize);
    let context = (2.0 / WINDOW) as usize;
    let recovery = 1usize.max((3.0 / WINDOW).round() as usize);
    let peak = |range: &[f64]| range.iter().copied().fold(f64::MIN, f64::max);
    let (mut best_index, mut best_duration) = (0, 0.0);
    let mut index = search_start;
    while index < levels.len() {
        if levels[index] >= silence {
            index += 1;
            continue;
        }
        let mut end = index + 1;
        while end < levels.len() && levels[end] < silence {
            end += 1;
        }
        let silence_duration = (end - index) as f64 * WINDOW;
        if silence_duration >= 0.3 && end as f64 * WINDOW <= duration - 4.0 {
            let before = peak(&levels[index.saturating_sub(context)..index]);
            let after = peak(&levels[end..levels.len().min(end + context)]);
            let quiet = average(&levels, index, end);
            let early = (index as f64 * WINDOW) < envelope.content_end * 0.8;
            if before >= silence * 2.0
                && after >= silence * 2.0
                && (!early
                    || !has_material_recovery(&levels, end, recovery, envelope.reference, quiet))
                && silence_duration > best_duration
            {
                (best_index, best_duration) = (index, silence_duration);
            }
        }
        index = end;
    }
    if best_index == 0 {
        return envelope.content_end;
    }
    let cliff = (silence * 2.0).max(envelope.reference * 0.65);
    let most = (4.0 / WINDOW) as usize;
    let mut start = best_index;
    while start > search_start && best_index - start < most && levels[start - 1] < cliff {
        start -= 1;
    }
    start as f64 * WINDOW
}

fn nearest_downbeat(downbeats: &[f64], target: f64, fallback: f64) -> f64 {
    if downbeats.is_empty() {
        return fallback;
    }
    let found = downbeats.partition_point(|d| *d < target);
    match found {
        0 => downbeats[0],
        n if n == downbeats.len() => downbeats[n - 1],
        n if target - downbeats[n - 1] <= downbeats[n] - target => downbeats[n - 1],
        n => downbeats[n],
    }
}

fn downbeat_at_or_before(downbeats: &[f64], target: f64, fallback: f64) -> f64 {
    if downbeats.is_empty() {
        return fallback;
    }
    match downbeats.partition_point(|d| *d <= target) {
        0 => downbeats[0],
        n => downbeats[n - 1],
    }
}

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
fn key_and_timbre(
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

/// Intro, outro, phrases and the places to mix in and out.
fn structure(envelope: &Envelope, song: &mut Song) {
    let levels = &envelope.levels;
    let phrase_seconds = if song.beat_interval > 0.0 {
        song.beat_interval * 32.0
    } else {
        16.0
    };
    let phrase_start = song
        .downbeats
        .first()
        .copied()
        .unwrap_or(envelope.audible_start);
    let first_window = (envelope.audible_start / WINDOW_SECONDS) as usize;
    let four_seconds = 1usize.max((4.0 / WINDOW_SECONDS) as usize);
    let three_seconds = 1usize.max((3.0 / WINDOW_SECONDS).round() as usize);
    let mut strong = first_window;
    let mut index = first_window;
    while index + four_seconds <= levels.len() {
        if average(levels, index, index + four_seconds) >= envelope.reference * 0.62 {
            strong = index;
            break;
        }
        index += 1;
    }
    let raw_intro = (phrase_start + phrase_seconds).max(strong as f64 * WINDOW_SECONDS);
    song.intro_end_time = nearest_downbeat(&song.downbeats, raw_intro, raw_intro)
        .max(envelope.audible_start)
        .min(envelope.content_end.min(48.0));
    let mut raw_outro = song
        .intro_end_time
        .max(envelope.content_end - phrase_seconds);
    let mut index = (song.intro_end_time.max(envelope.content_end * 0.6) / WINDOW_SECONDS) as usize;
    while index + four_seconds < levels.len() {
        let section = average(levels, index, index + four_seconds);
        let tail = average(levels, index, levels.len());
        if section < envelope.reference * 0.68
            && tail < envelope.reference * 0.72
            && !has_quiet_then_recovery(levels, index, three_seconds, envelope.reference)
        {
            raw_outro = index as f64 * WINDOW_SECONDS;
            break;
        }
        index += 1;
    }
    song.outro_start_time = nearest_downbeat(&song.downbeats, raw_outro, raw_outro)
        .max(song.intro_end_time)
        .min(envelope.content_end);
    let mut bounds = vec![phrase_start];
    let mut time = phrase_start + phrase_seconds;
    while time < envelope.content_end {
        bounds.push(time);
        time += phrase_seconds;
    }
    bounds.extend([song.intro_end_time, song.outro_start_time]);
    if bounds
        .last()
        .is_none_or(|last| *last < envelope.content_end - 0.05)
    {
        bounds.push(envelope.content_end);
    }
    bounds.sort_by(f64::total_cmp);
    bounds.dedup_by(|right, left| (*left - *right).abs() < 0.05);
    song.phrases = bounds
        .windows(2)
        .map(|pair| {
            let (start, end) = (pair[0], pair[1]);
            let energy = average(
                levels,
                (start / WINDOW_SECONDS) as usize,
                (end / WINDOW_SECONDS).ceil() as usize,
            );
            let kind = if end <= song.intro_end_time + 0.1 {
                "intro"
            } else if start >= song.outro_start_time - 0.1 {
                "outro"
            } else if energy < envelope.reference * 0.58 {
                "breakdown"
            } else {
                "body"
            };
            let confidence = (energy / envelope.reference.max(1e-6)).clamp(0.0, 1.0);
            Phrase {
                start,
                end,
                kind,
                confidence,
            }
        })
        .collect();
    song.phrase_boundaries = bounds;
    let eight_bars = if song.beat_interval > 0.0 {
        phrase_start + song.beat_interval * 32.0
    } else {
        song.intro_end_time
    };
    let latest = envelope
        .audible_start
        .max(36f64.min(envelope.content_end * 0.28));
    let target = latest.min(eight_bars);
    song.mix_in_time = downbeat_at_or_before(&song.downbeats, target, target)
        .max(envelope.audible_start)
        .min(latest);
    let cue = (song.mix_in_time / WINDOW_SECONDS) as usize;
    let cue_energy = average(levels, cue, cue + four_seconds);
    song.mix_in_confidence = (song.beat_confidence * 0.65
        + (cue_energy / envelope.reference.max(1e-6)).clamp(0.0, 1.0) * 0.35)
        .clamp(0.0, 1.0);
    let mut ins = vec![Cue {
        time: song.audible_start_time,
        score: 0.8,
        kind: "pickup",
    }];
    if song.mix_in_time > song.audible_start_time + 0.1 {
        ins.push(Cue {
            time: song.mix_in_time,
            score: 0.9,
            kind: "intro_drop",
        });
    }
    if eight_bars > song.mix_in_time + 0.5 && eight_bars < envelope.content_end * 0.4 {
        let time = downbeat_at_or_before(&song.downbeats, eight_bars, eight_bars);
        ins.push(Cue {
            time,
            score: 0.95,
            kind: "main_drop",
        });
    }
    song.mix_in_candidates = ins;
    let mut outs = Vec::new();
    if song.mix_out_time > 0.0 && song.mix_out_time < envelope.content_end - 1.0 {
        outs.push(Cue {
            time: song.mix_out_time,
            score: 0.95,
            kind: "energy_cliff",
        });
    }
    outs.push(Cue {
        time: song.outro_start_time,
        score: 0.9,
        kind: "outro_start",
    });
    outs.push(Cue {
        time: envelope.content_end,
        score: 0.75,
        kind: "content_end",
    });
    song.mix_out_candidates = outs;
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
