//! The two models, as Ciel Desktop runs them (`automix/analysis/models.ts`, itself from
//! Ciel Android's BeatTracker and VocalTracker): beats and downbeats from Beat This!, and
//! how much of each moment is voice from open-unmix.
//
// Ported from Orchard (https://github.com/SFG5453/Orchard) by way of Ciel Android and
// Ciel Desktop. Copyright (C) 2026 SFG545 (original Orchard implementation),
// Copyright (C) 2026 Kushagra Singh (Ciel adaptation). AGPL-3.0-or-later: combined into
// Ciel (GPL-3.0) per AGPLv3 section 13, and itself still governed by the AGPLv3. Both
// models' weights are MIT (Beat This!: CPJKU; open-unmix umxhq: Sony, Inria).

use std::sync::{Mutex, OnceLock, PoisonError};

use anyhow::{Context, Result};
use ort::{session::Session, value::Tensor};

use super::spectra::{
    BEAT_HOP, BEAT_MELS, BEAT_RATE, VOCAL_BINS, VOCAL_HOP, VOCAL_RATE, beat_spectrogram,
    vocal_spectrogram,
};

const BEAT_MODEL: &[u8] = include_bytes!("../../models/beat_this_final0_q8.onnx");
const VOCAL_MODEL: &[u8] = include_bytes!("../../models/vocals_umxhq_int8.onnx");

/// Frames a second of the beat model's answers: 50.
pub const BEAT_FPS: f64 = BEAT_RATE / BEAT_HOP as f64;
const CHUNK_FRAMES: usize = 1500;
const BORDER_FRAMES: usize = 6;
const PEAK_WINDOW: usize = 7;
const MIN_BEATS: usize = 8;
/// The vocal model's fixed width: about 22.3 seconds.
pub const VOCAL_FRAMES: usize = 960;
pub const VOCAL_FPS: f64 = VOCAL_RATE / VOCAL_HOP as f64;
pub const VOCAL_WINDOW_SEC: f64 = (VOCAL_FRAMES - 2) as f64 * VOCAL_HOP as f64 / VOCAL_RATE;

/// Beat This!'s answer over one stretch of a song, on the song's own clock.
#[derive(Clone, Debug, PartialEq)]
pub struct Beats {
    pub beats: Vec<f64>,
    pub downbeats: Vec<f64>,
    pub bpm: f64,
    /// The phone's scale: 0.35 to 0.95, beatmatchable from 0.55.
    pub confidence: f64,
}

/// How much of each frame is voice, 0 to 1, `VOCAL_FPS` frames a second.
pub type VocalCurve = Vec<f32>;

fn session(
    cell: &'static OnceLock<Option<Mutex<Session>>>,
    model: &[u8],
) -> Result<&'static Mutex<Session>> {
    static ENVIRONMENT: OnceLock<Option<ort::environment::Environment>> = OnceLock::new();
    let opened = cell.get_or_init(|| {
        let environment = ENVIRONMENT
            .get_or_init(|| ort::init().with_name("ciel").build().ok())
            .as_ref()?;
        let session = Session::builder(environment)
            .and_then(|mut builder| builder.commit_from_memory(model))
            .inspect_err(|problem| eprintln!("automix: a model won't load: {problem}"));
        session.ok().map(Mutex::new)
    });
    opened.as_ref().context("the model couldn't be loaded")
}

fn run(
    cell: &'static OnceLock<Option<Mutex<Session>>>,
    model: &[u8],
    shape: Vec<usize>,
    input: Vec<f32>,
) -> Result<Vec<Vec<f32>>> {
    let session = session(cell, model)?;
    let mut session = session.lock().unwrap_or_else(PoisonError::into_inner);
    let outputs = session.run(ort::inputs![Tensor::from_array((shape, input))?])?;
    outputs
        .iter()
        .map(|(_, value)| Ok(value.try_extract_tensor::<f32>()?.1.to_vec()))
        .collect()
}

fn beat_model(shape: Vec<usize>, input: Vec<f32>) -> Result<Vec<Vec<f32>>> {
    static CELL: OnceLock<Option<Mutex<Session>>> = OnceLock::new();
    run(&CELL, BEAT_MODEL, shape, input)
}

fn vocal_model(shape: Vec<usize>, input: Vec<f32>) -> Result<Vec<Vec<f32>>> {
    static CELL: OnceLock<Option<Mutex<Session>>> = OnceLock::new();
    run(&CELL, VOCAL_MODEL, shape, input)
}

/// Beats and downbeats of mono sound at 22,050 Hz, `offset` seconds into the song.
/// Nothing when the model won't run or finds no plausible beat.
pub fn beats(samples: &[f32], offset: f64) -> Option<Beats> {
    let (values, frames) = beat_spectrogram(samples);
    if frames == 0 {
        return None;
    }
    let (mut beat_logits, mut down_logits) = (vec![0f32; frames], vec![0f32; frames]);
    let stride = CHUNK_FRAMES - 2 * BORDER_FRAMES;
    let mut start = 0;
    while start < frames {
        let length = CHUNK_FRAMES.min(frames - start);
        if length <= 2 * BORDER_FRAMES && start > 0 {
            break;
        }
        let chunk = values[start * BEAT_MELS..(start + length) * BEAT_MELS].to_vec();
        let out = beat_model(vec![1, length, BEAT_MELS], chunk)
            .inspect_err(|problem| eprintln!("automix: beats: {problem:#}"))
            .ok()?;
        let (beat, down) = (out.first()?, out.get(1)?);
        let keep_from = if start == 0 { 0 } else { BORDER_FRAMES };
        let keep_to = if start + length >= frames {
            length
        } else {
            length - BORDER_FRAMES
        };
        for i in keep_from..keep_to {
            beat_logits[start + i] = beat[i];
            down_logits[start + i] = down[i];
        }
        if start + length >= frames {
            break;
        }
        start += stride;
    }
    let beat_frames = pick_peaks(&beat_logits);
    let beats: Vec<f64> = beat_frames.iter().map(|f| f / BEAT_FPS + offset).collect();
    if beats.len() < MIN_BEATS {
        return None;
    }
    let bpm = tempo_from_beats(&beats);
    if bpm <= 0.0 {
        return None;
    }
    let nearest = |time: f64| {
        beats.iter().copied().fold(beats[0], |best, beat| {
            if (beat - time).abs() < (best - time).abs() {
                beat
            } else {
                best
            }
        })
    };
    let mut downbeats: Vec<f64> = pick_peaks(&down_logits)
        .iter()
        .map(|f| nearest(f / BEAT_FPS + offset))
        .collect();
    downbeats.sort_by(f64::total_cmp);
    downbeats.dedup();
    let strengths: Vec<f64> = beat_frames
        .iter()
        .map(|f| {
            beat_logits
                .get(f.round() as usize)
                .copied()
                .map_or(0.0, f64::from)
        })
        .collect();
    let confidence = grid_confidence(&beats, &strengths);
    Some(Beats {
        beats,
        downbeats,
        bpm,
        confidence,
    })
}

/// Local peaks over seven frames with a positive logit, neighbours merged, then placed
/// between frames by a parabola.
pub fn pick_peaks(logits: &[f32]) -> Vec<f64> {
    let half = PEAK_WINDOW as i64 / 2;
    let peaks: Vec<usize> = (0..logits.len())
        .filter(|&i| {
            logits[i] > 0.0
                && (-half..=half).all(|o| {
                    let n = i as i64 + o;
                    n < 0 || n >= logits.len() as i64 || logits[n as usize] <= logits[i]
                })
        })
        .collect();
    let mut merged = Vec::new();
    let mut i = 0;
    while i < peaks.len() {
        let (mut mean, mut count) = (peaks[i] as f64, 1.0);
        while i + 1 < peaks.len() && peaks[i + 1] as f64 - mean <= 1.0 {
            i += 1;
            count += 1.0;
            mean += (peaks[i] as f64 - mean) / count;
        }
        // JavaScript's Math.round: halves go up.
        merged.push((mean + 0.5).floor() as usize);
        i += 1;
    }
    merged
        .into_iter()
        .map(|f| {
            if f == 0 || f + 1 >= logits.len() {
                return f as f64;
            }
            let [l, c, r] = [logits[f - 1], logits[f], logits[f + 1]].map(f64::from);
            let d = l - 2.0 * c + r;
            if d.abs() <= 1e-9 {
                f as f64
            } else {
                f as f64 + (0.5 * (l - r) / d).clamp(-0.5, 0.5)
            }
        })
        .collect()
}

/// The upper middle, as `sorted[length >> 1]`.
fn median(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted[sorted.len() / 2]
}

fn gaps(beats: &[f64]) -> Vec<f64> {
    beats.windows(2).map(|pair| pair[1] - pair[0]).collect()
}

pub fn tempo_from_beats(beats: &[f64]) -> f64 {
    if beats.len() < MIN_BEATS {
        return 0.0;
    }
    let gaps = gaps(beats);
    let rough = median(&gaps);
    if rough <= 0.0 {
        return 0.0;
    }
    let kept: Vec<f64> = gaps
        .iter()
        .copied()
        .filter(|g| (g - rough).abs() <= rough * 0.2)
        .collect();
    let interval = median(if kept.len() >= 4 { &kept } else { &gaps });
    if interval <= 0.0 {
        return 0.0;
    }
    let bpm = 60.0 / interval;
    if (40.0..=220.0).contains(&bpm) {
        bpm
    } else {
        0.0
    }
}

/// How regular the beats are and how sure the peaks, at most 0.95.
pub fn grid_confidence(beats: &[f64], peak_logits: &[f64]) -> f64 {
    if beats.len() < MIN_BEATS {
        return 0.0;
    }
    let gaps = gaps(beats);
    let interval = median(&gaps);
    if interval <= 0.0 {
        return 0.0;
    }
    let regular = gaps
        .iter()
        .filter(|g| (*g - interval).abs() <= interval * 0.1)
        .count() as f64
        / gaps.len() as f64;
    let strength = 1.0 / (1.0 + (-(median(peak_logits) - 0.5)).exp());
    (0.35 + 0.4 * regular + 0.25 * strength).clamp(0.0, 0.95)
}

/// The mix's sizes and the model's voice, `[channel][bin][VOCAL_FRAMES]`, and how many
/// frames are the window's own.
fn vocal_run(left: &[f32], right: &[f32]) -> Option<(Vec<f32>, Vec<f32>, usize)> {
    let (sizes, frames) = vocal_spectrogram(left, right);
    if frames == 0 || frames > VOCAL_FRAMES {
        return None;
    }
    // The model's width is fixed: the frames after the window's are silence.
    let mut input = vec![0f32; 2 * VOCAL_BINS * VOCAL_FRAMES];
    for row in 0..2 * VOCAL_BINS {
        input[row * VOCAL_FRAMES..row * VOCAL_FRAMES + frames]
            .copy_from_slice(&sizes[row * frames..(row + 1) * frames]);
    }
    let out = vocal_model(vec![1, 2, VOCAL_BINS, VOCAL_FRAMES], input.clone())
        .inspect_err(|problem| eprintln!("automix: voice: {problem:#}"))
        .ok()?;
    Some((input, out.into_iter().next()?, frames))
}

fn share(mix: f32, voice: f32) -> f32 {
    if mix > 1e-6 {
        (voice / mix).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// How much of each frame of a stereo window at 44.1 kHz (at most `VOCAL_WINDOW_SEC`)
/// is voice: the model's mask averaged over 200 Hz to 4 kHz.
pub fn vocal_curve(left: &[f32], right: &[f32]) -> Option<VocalCurve> {
    let (input, target, frames) = vocal_run(left, right)?;
    let fft = (VOCAL_BINS - 1) * 2;
    let low = (200.0 * fft as f64 / VOCAL_RATE).floor() as usize;
    let high = (VOCAL_BINS - 1).min((4000.0 * fft as f64 / VOCAL_RATE).ceil() as usize);
    let curve = (0..frames)
        .map(|f| {
            let (mut sum, mut count) = (0.0, 0);
            for channel in 0..2 {
                for bin in low..=high {
                    let i = (channel * VOCAL_BINS + bin) * VOCAL_FRAMES + f;
                    if input[i] <= 1e-6 {
                        continue;
                    }
                    sum += share(input[i], target[i]);
                    count += 1;
                }
            }
            if count > 0 { sum / count as f32 } else { 0.0 }
        })
        .collect();
    Some(curve)
}

/// Karaoke's whole mask for one window: a byte a cell, 255 all voice,
/// `[channel][bin][frame]` over the window's own frames, frame `f` centred on sample
/// `f * 1024`.
pub fn vocal_mask(left: &[f32], right: &[f32]) -> Option<(Vec<u8>, usize)> {
    let (input, target, frames) = vocal_run(left, right)?;
    let mut values = vec![0u8; 2 * VOCAL_BINS * frames];
    for row in 0..2 * VOCAL_BINS {
        for f in 0..frames {
            let i = row * VOCAL_FRAMES + f;
            values[row * frames + f] = (share(input[i], target[i]) * 255.0 + 0.5).floor() as u8;
        }
    }
    Some((values, frames))
}

/// For the parity check against the C++ and the browser.
pub fn beat_logits(samples: &[f32]) -> Option<(Vec<f32>, Vec<f32>)> {
    let (values, frames) = beat_spectrogram(samples);
    let length = frames.min(CHUNK_FRAMES);
    let out = beat_model(
        vec![1, length, BEAT_MELS],
        values[..length * BEAT_MELS].to_vec(),
    )
    .ok()?;
    let mut out = out.into_iter();
    Some((out.next()?, out.next()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peaks_merge_and_land_between_frames() {
        let logits = [
            -1.0, 0.5, 2.0, 2.0, 0.5, -1.0, -1.0, -1.0, -1.0, -1.0, 3.0, 1.0, -1.0,
        ];
        let peaks = pick_peaks(&logits);
        assert_eq!(peaks.len(), 2, "{peaks:?}");
        assert!(
            (peaks[1] - 9.875).abs() < 1e-9 || peaks[1] > 9.5,
            "{peaks:?}"
        );
    }

    #[test]
    fn a_steady_grid_is_trusted() {
        let beats: Vec<f64> = (0..32).map(|i| f64::from(i) * 0.5).collect();
        assert!((tempo_from_beats(&beats) - 120.0).abs() < 1e-9);
        assert!((grid_confidence(&beats, &[3.0; 32]) - 0.95).abs() < 1e-9);
    }

    /// Runs the real models, so a few seconds.
    #[test]
    fn both_models_answer() {
        let rate = BEAT_RATE as usize;
        let clicks: Vec<f32> = (0..rate * 20)
            .map(|i| {
                if i % (rate / 2) < 200 {
                    ((i % 200) as f32 * 0.4).sin()
                } else {
                    0.0
                }
            })
            .collect();
        let found = beats(&clicks, 0.0).expect("beats");
        assert!((found.bpm - 120.0).abs() < 3.0, "{found:?}");
        let tone: Vec<f32> = (0..44100 * 5)
            .map(|i| (i as f32 * 0.06).sin() * 0.3)
            .collect();
        let curve = vocal_curve(&tone, &tone).expect("voice");
        assert_eq!(curve.len(), 44100 * 5 / VOCAL_HOP + 1);
        assert!(curve.iter().all(|v| (0.0..=1.0).contains(v)));
    }
}
