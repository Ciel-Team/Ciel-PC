//! Karaoke's better voice mask: SCNet (MIT, github.com/starrytong/SCNet, as exported by
//! demixr/scnet-executorch v0.1.2) splits 7.8 s at a time into drums, bass, other and
//! vocals, as the phone's `StemSeparator.kt` runs it. The export keeps the STFT outside
//! the model: a rectangular-window, normalised STFT, centred with reflected edges, and
//! the whole spectrum shifted and scaled by its mean and spread.
//!
//! What karaoke keeps is the voice's share of each bin's power, a byte a cell laid out
//! `[channel][bin][frame]`, frame `f` centred on sample `f * 1024`: the same grid as
//! `vocal_mask`, so either can cut.

use super::{
    models::Model,
    spectra::{Complex, fft},
};

const FFT: usize = 4096;
const HOP: usize = 1024;
const BINS: usize = FFT / 2 + 1;
/// The model's segment, and the length its fixed frames cover.
const SEGMENT: usize = 343_980;
const PADDED: usize = 345_088;
const FRAMES: usize = PADDED / HOP + 1;
/// Frames each segment answers for: those centred inside it.
const STEP_FRAMES: usize = (SEGMENT - 1) / HOP + 1;
const STEMS: usize = 4;
const VOCALS: usize = 3;

/// The voice mask of a stereo stretch at 44.1 kHz, any length: frames `len / 1024 + 1`.
pub fn stem_vocal_mask(model: &Model, left: &[f32], right: &[f32]) -> Option<(Vec<u8>, usize)> {
    if left.len() != right.len() || left.is_empty() {
        return None;
    }
    let frames = left.len() / HOP + 1;
    let mut mask = vec![0u8; 2 * BINS * frames];
    for first in (0..frames).step_by(STEP_FRAMES) {
        let from = first * HOP;
        let to = (from + SEGMENT).min(left.len());
        let shares = segment(model, &left[from.min(to)..to], &right[from.min(to)..to])?;
        let count = STEP_FRAMES.min(frames - first);
        for row in 0..2 * BINS {
            for frame in 0..count {
                mask[row * frames + first + frame] = shares[row * FRAMES + frame];
            }
        }
    }
    Some((mask, frames))
}

// shortcut: segments meet without overlap, so a cut can change a little at each 7.8 s seam; overlap and blend them if that is heard.
/// The voice's share, `[channel][bin][frame]` over the model's own frames.
fn segment(model: &Model, left: &[f32], right: &[f32]) -> Option<Vec<u8>> {
    let mut input = vec![0f32; 4 * BINS * FRAMES];
    spectrum(left, 0, &mut input);
    spectrum(right, 1, &mut input);
    let count = input.len() as f64;
    let mean = input.iter().map(|&v| f64::from(v)).sum::<f64>() / count;
    let spread = (input
        .iter()
        .map(|&v| (f64::from(v) - mean).powi(2))
        .sum::<f64>()
        / (count - 1.0))
        .sqrt();
    let scale = 1.0 / (1e-5 + spread);
    input
        .iter_mut()
        .for_each(|v| *v = ((f64::from(*v) - mean) * scale) as f32);
    let out = model
        .run(vec![1, 4, BINS, FRAMES], input)
        .inspect_err(|problem| eprintln!("karaoke: stems: {problem:#}"))
        .ok()?
        .into_iter()
        .next()
        .filter(|out| out.len() == STEMS * 4 * BINS * FRAMES)?;
    let (mean, spread) = (mean as f32, spread as f32);
    let value = |stem: usize, part: usize, bin: usize, frame: usize| {
        out[((stem * 4 + part) * BINS + bin) * FRAMES + frame] * spread + mean
    };
    let mut shares = vec![0u8; 2 * BINS * FRAMES];
    for channel in 0..2 {
        for bin in 0..BINS {
            for frame in 0..FRAMES {
                let power = |stem| {
                    let (re, im) = (
                        value(stem, 2 * channel, bin, frame),
                        value(stem, 2 * channel + 1, bin, frame),
                    );
                    re * re + im * im
                };
                let total: f32 = (0..STEMS).map(power).sum();
                let share = if total > 0.0 {
                    power(VOCALS) / total
                } else {
                    0.25
                };
                shares[(channel * BINS + bin) * FRAMES + frame] = (share * 255.0).round() as u8;
            }
        }
    }
    Some(shares)
}

/// One channel's spectrum into the model's input: real then imaginary planes.
fn spectrum(samples: &[f32], channel: usize, into: &mut [f32]) {
    let half = FFT / 2;
    let at = |i: usize| samples.get(i).copied().unwrap_or(0.0);
    let mut padded = vec![0f32; PADDED + FFT];
    for i in 0..PADDED {
        padded[half + i] = at(i);
    }
    for i in 1..=half {
        padded[half - i] = at(i);
        padded[half + PADDED - 1 + i] = at(PADDED - 1 - i);
    }
    let norm = 1.0 / (FFT as f64).sqrt();
    let (real, imaginary) = (
        (2 * channel) * BINS * FRAMES,
        (2 * channel + 1) * BINS * FRAMES,
    );
    let mut values = vec![Complex::default(); FFT];
    for frame in 0..FRAMES {
        let start = frame * HOP;
        for (value, &sample) in values.iter_mut().zip(&padded[start..start + FFT]) {
            *value = Complex {
                re: f64::from(sample),
                im: 0.0,
            };
        }
        fft(&mut values);
        for (bin, value) in values.iter().take(BINS).enumerate() {
            into[real + bin * FRAMES + frame] = (value.re * norm) as f32;
            into[imaginary + bin * FRAMES + frame] = (value.im * norm) as f32;
        }
    }
}
