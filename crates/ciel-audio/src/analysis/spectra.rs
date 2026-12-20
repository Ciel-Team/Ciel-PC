//! What the two models hear: Beat This!'s log-mel spectrogram and open-unmix's linear
//! one, from Ciel Android's `mel_spectrogram.cpp` and `vocal_spectrogram.cpp`. Every
//! constant is the networks' training data's, so none may change.
//
// Ported from Orchard (https://github.com/SFG5453/Orchard) by way of Ciel Android.
// Copyright (C) 2026 SFG545 (original Orchard implementation)
// Copyright (C) 2026 Kushagra Singh (BitChord adaptation)
// AGPL-3.0-or-later: combined into Ciel (GPL-3.0) per AGPLv3 section 13, and itself
// still governed by the AGPLv3. See LICENSE-AGPL in this folder.

use std::f64::consts::PI;

pub const BEAT_RATE: f64 = 22050.0;
pub const BEAT_MELS: usize = 128;
const BEAT_FFT: usize = 1024;
pub const BEAT_HOP: usize = 441;

pub const VOCAL_RATE: f64 = 44100.0;
const VOCAL_FFT: usize = 4096;
pub const VOCAL_BINS: usize = VOCAL_FFT / 2 + 1;
pub const VOCAL_HOP: usize = 1024;

#[derive(Clone, Copy, Default)]
pub(crate) struct Complex {
    pub re: f64,
    pub im: f64,
}

impl Complex {
    fn times(self, other: Self) -> Self {
        Self {
            re: self.re * other.re - self.im * other.im,
            im: self.re * other.im + self.im * other.re,
        }
    }

    pub fn size(self) -> f64 {
        self.re.hypot(self.im)
    }
}

/// Radix-2 and in place, as the native code, so the numbers round the same way.
pub(crate) fn fft(values: &mut [Complex]) {
    let size = values.len();
    let mut swapped = 0;
    for index in 1..size {
        let mut bit = size >> 1;
        while swapped & bit != 0 {
            swapped ^= bit;
            bit >>= 1;
        }
        swapped ^= bit;
        if index < swapped {
            values.swap(index, swapped);
        }
    }
    let mut length = 2;
    while length <= size {
        let angle = -2.0 * PI / length as f64;
        let root = Complex {
            re: angle.cos(),
            im: angle.sin(),
        };
        for start in (0..size).step_by(length) {
            let mut weight = Complex { re: 1.0, im: 0.0 };
            for offset in 0..length / 2 {
                let even = values[start + offset];
                let odd = values[start + offset + length / 2].times(weight);
                values[start + offset] = Complex {
                    re: even.re + odd.re,
                    im: even.im + odd.im,
                };
                values[start + offset + length / 2] = Complex {
                    re: even.re - odd.re,
                    im: even.im - odd.im,
                };
                weight = weight.times(root);
            }
        }
        length <<= 1;
    }
}

/// Periodic, as `torch.hann_window`.
fn hann(size: usize) -> Vec<f64> {
    (0..size)
        .map(|i| 0.5 - 0.5 * (2.0 * PI * i as f64 / size as f64).cos())
        .collect()
}

/// `torch.stft(center=True, pad_mode="reflect")`.
fn reflect(samples: &[f32], pad: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(samples.len() + 2 * pad);
    out.extend((1..=pad).rev().map(|i| samples[i]));
    out.extend_from_slice(samples);
    out.extend((1..=pad).map(|i| samples[samples.len() - 1 - i]));
    out
}

/// Each frame's spectrum's sizes, frame after frame.
fn frames(samples: &[f32], size: usize, hop: usize, mut each: impl FnMut(usize, &[f64])) -> usize {
    let pad = size / 2;
    if samples.len() <= pad + 1 {
        return 0;
    }
    let padded = reflect(samples, pad);
    let count = (padded.len() - size) / hop + 1;
    let window = hann(size);
    let mut spectrum = vec![Complex::default(); size];
    let mut sizes = vec![0.0; size / 2 + 1];
    for frame in 0..count {
        let start = frame * hop;
        for (i, value) in spectrum.iter_mut().enumerate() {
            *value = Complex {
                re: f64::from(padded[start + i]) * window[i],
                im: 0.0,
            };
        }
        fft(&mut spectrum);
        for (out, value) in sizes.iter_mut().zip(&spectrum) {
            *out = value.size();
        }
        each(frame, &sizes);
    }
    count
}

fn hz_to_mel(hz: f64) -> f64 {
    let (f_sp, min_log_hz) = (200.0 / 3.0, 1000.0);
    let logstep = 6.4f64.ln() / 27.0;
    if hz >= min_log_hz {
        min_log_hz / f_sp + (hz / min_log_hz).ln() / logstep
    } else {
        hz / f_sp
    }
}

fn mel_to_hz(mel: f64) -> f64 {
    let (f_sp, min_log_hz) = (200.0 / 3.0, 1000.0);
    let logstep = 6.4f64.ln() / 27.0;
    if mel >= min_log_hz / f_sp {
        min_log_hz * (logstep * (mel - min_log_hz / f_sp)).exp()
    } else {
        f_sp * mel
    }
}

/// Triangular Slaney filters with a peak of one, 30 Hz to 11 kHz.
fn filterbank() -> Vec<(usize, Vec<f64>)> {
    let bins = BEAT_FFT / 2 + 1;
    let (low, high) = (hz_to_mel(30.0), hz_to_mel(11000.0));
    let edges: Vec<f64> = (0..BEAT_MELS + 2)
        .map(|i| mel_to_hz(low + (high - low) * i as f64 / (BEAT_MELS + 1) as f64))
        .collect();
    let to_bin = |hz: f64| hz * BEAT_FFT as f64 / BEAT_RATE;
    (0..BEAT_MELS)
        .map(|mel| {
            let (left, centre, right) = (edges[mel], edges[mel + 1], edges[mel + 2]);
            let first = to_bin(left).floor().max(0.0) as usize;
            let last = (bins - 1).min(to_bin(right).ceil() as usize);
            if last < first {
                return (first, Vec::new());
            }
            let weights = (first..=last)
                .map(|bin| {
                    let hz = bin as f64 * BEAT_RATE / BEAT_FFT as f64;
                    let rising = if centre > left {
                        (hz - left) / (centre - left)
                    } else {
                        0.0
                    };
                    let falling = if right > centre {
                        (right - hz) / (right - centre)
                    } else {
                        0.0
                    };
                    rising.min(falling).max(0.0)
                })
                .collect();
            (first, weights)
        })
        .collect()
}

/// Rows of 128 log-mel values, 50 a second, from mono sound at 22,050 Hz.
pub fn beat_spectrogram(samples: &[f32]) -> (Vec<f32>, usize) {
    let filters = filterbank();
    let norm = (BEAT_FFT as f64).sqrt();
    let mut values = Vec::new();
    let count = frames(samples, BEAT_FFT, BEAT_HOP, |_, sizes| {
        for (first, weights) in &filters {
            let energy: f64 = weights
                .iter()
                .enumerate()
                .map(|(k, w)| sizes[first + k] / norm * w)
                .sum();
            values.push((1000.0 * energy.max(1e-10)).ln_1p() as f32);
        }
    });
    (values, count)
}

/// Sizes laid out `[channel][bin][frame]`, as the vocal model takes them, from stereo
/// at 44.1 kHz.
pub fn vocal_spectrogram(left: &[f32], right: &[f32]) -> (Vec<f32>, usize) {
    if left.len() != right.len() || left.len() <= VOCAL_FFT / 2 + 1 {
        return (Vec::new(), 0);
    }
    // The padded length less one window is the length itself.
    let count = left.len() / VOCAL_HOP + 1;
    let mut values = vec![0f32; 2 * VOCAL_BINS * count];
    for (channel, samples) in [left, right].into_iter().enumerate() {
        let base = channel * VOCAL_BINS * count;
        frames(samples, VOCAL_FFT, VOCAL_HOP, |frame, sizes| {
            for (bin, size) in sizes.iter().enumerate() {
                values[base + bin * count + frame] = *size as f32;
            }
        });
    }
    (values, count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fft_finds_a_tone_in_its_bin() {
        let mut values: Vec<Complex> = (0..64)
            .map(|i| Complex {
                re: (2.0 * PI * 5.0 * i as f64 / 64.0).cos(),
                im: 0.0,
            })
            .collect();
        fft(&mut values);
        assert!((values[5].size() - 32.0).abs() < 1e-9);
        assert!(values[6].size() < 1e-9);
    }

    #[test]
    fn spectrograms_have_the_models_shapes() {
        let second = vec![0.1f32; 22050];
        let (values, count) = beat_spectrogram(&second);
        assert_eq!((count, values.len()), (51, 51 * BEAT_MELS));
        let stereo = vec![0.1f32; 44100];
        let (values, count) = vocal_spectrogram(&stereo, &stereo);
        assert_eq!((count, values.len()), (44, 2 * VOCAL_BINS * 44));
    }
}
