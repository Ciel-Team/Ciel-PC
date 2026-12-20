//! Ciel Android's resampler (`shared/native/analyzer/resampler.cpp`), so the analyser
//! hears exactly what it hears there: a Blackman-windowed sinc with 32 zero crossings,
//! polyphase for whole rates, a tabled kernel otherwise.
//
// Ported from Orchard (https://github.com/SFG5453/Orchard) by way of Ciel Android.
// Copyright (C) 2026 SFG545 (original Orchard implementation)
// Copyright (C) 2026 Kushagra Singh (BitChord adaptation)
// AGPL-3.0-or-later: combined into Ciel (GPL-3.0) per AGPLv3 section 13, and itself
// still governed by the AGPLv3. See LICENSE-AGPL in this folder.

use std::f64::consts::PI;

const ZERO_CROSSINGS: f64 = 32.0;
const KERNEL_RESOLUTION: f64 = 512.0;
const MAX_PHASES: i64 = 1024;

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        return 1.0;
    }
    (PI * x).sin() / (PI * x)
}

fn blackman(position: f64) -> f64 {
    0.42 - 0.5 * (2.0 * PI * position).cos() + 0.08 * (4.0 * PI * position).cos()
}

fn kernel_at(offset: f64, cutoff: f64, half_width: f64) -> f64 {
    let offset = offset.abs();
    if offset >= half_width {
        return 0.0;
    }
    let window = blackman((offset + half_width) / (2.0 * half_width));
    2.0 * cutoff * sinc(2.0 * cutoff * offset) * window
}

fn whole_rate(rate: f64) -> Option<i64> {
    let rounded = rate.round();
    (rounded >= 1.0 && (rate - rounded).abs() <= 1e-9).then_some(rounded as i64)
}

fn gcd(mut a: i64, mut b: i64) -> i64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

fn polyphase(input: &[f32], input_rate: i64, output_rate: i64) -> Option<Vec<f32>> {
    let divisor = gcd(input_rate, output_rate);
    let (up, down) = (output_rate / divisor, input_rate / divisor);
    if up > MAX_PHASES {
        return None;
    }
    let ratio = up as f64 / down as f64;
    let cutoff = 0.5 * ratio.min(1.0);
    let half_width = ZERO_CROSSINGS / (2.0 * cutoff);
    let count = (input.len() as f64 * ratio).floor() as usize;
    if count == 0 {
        return Some(Vec::new());
    }
    let reach = half_width.ceil() as i64 + 1;
    let taps = 2 * reach + 1;
    let mut weights = vec![0f32; (up * taps) as usize];
    for phase in 0..up {
        let fraction = phase as f64 / up as f64;
        let row: Vec<f64> = (0..taps)
            .map(|k| kernel_at(fraction - (k - reach) as f64, cutoff, half_width))
            .collect();
        let sum: f64 = row.iter().sum();
        for (k, value) in row.iter().enumerate() {
            weights[(phase * taps) as usize + k] = if sum != 0.0 {
                (value / sum) as f32
            } else {
                0.0
            };
        }
    }
    let size = input.len() as i64;
    let out = (0..count)
        .map(|index| {
            let position = index as i64 * down;
            let (whole, phase) = (position / up, position % up);
            let row = &weights[(phase * taps) as usize..((phase + 1) * taps) as usize];
            let first = whole - reach;
            if first >= 0 && first + taps <= size {
                let run = &input[first as usize..(first + taps) as usize];
                row.iter().zip(run).map(|(w, s)| w * s).sum()
            } else {
                let (mut sum, mut weight_sum) = (0.0f64, 0.0f64);
                for (k, &w) in row.iter().enumerate() {
                    let tap = (first + k as i64).clamp(0, size - 1) as usize;
                    sum += f64::from(w) * f64::from(input[tap]);
                    weight_sum += f64::from(w);
                }
                if weight_sum != 0.0 {
                    (sum / weight_sum) as f32
                } else {
                    0.0
                }
            }
        })
        .collect();
    Some(out)
}

/// Mono sound from one rate to another.
pub fn resample(input: &[f32], input_rate: f64, output_rate: f64) -> Vec<f32> {
    if input.is_empty() || input_rate <= 0.0 || output_rate <= 0.0 {
        return Vec::new();
    }
    if (input_rate - output_rate).abs() < 1e-6 {
        return input.to_vec();
    }
    if let (Some(from), Some(to)) = (whole_rate(input_rate), whole_rate(output_rate))
        && let Some(out) = polyphase(input, from, to)
    {
        return out;
    }
    let ratio = output_rate / input_rate;
    let cutoff = 0.5 * ratio.min(1.0);
    let half_width = ZERO_CROSSINGS / (2.0 * cutoff);
    let count = (input.len() as f64 * ratio).floor() as usize;
    let table_size = (half_width * KERNEL_RESOLUTION).ceil() as usize + 2;
    let kernel: Vec<f64> = (0..table_size)
        .map(|index| {
            let offset = index as f64 / KERNEL_RESOLUTION;
            let window = blackman((offset + half_width) / (2.0 * half_width));
            2.0 * cutoff * sinc(2.0 * cutoff * offset) * window
        })
        .collect();
    let last = input.len() as i64 - 1;
    (0..count)
        .map(|index| {
            let centre = index as f64 / ratio;
            let (first_tap, last_tap) = (
                (centre - half_width).ceil() as i64,
                (centre + half_width).floor() as i64,
            );
            let (mut sum, mut weight_sum) = (0.0, 0.0);
            for tap in first_tap..=last_tap {
                let scaled = (centre - tap as f64).abs() * KERNEL_RESOLUTION;
                let slot = scaled as usize;
                if slot + 1 >= table_size {
                    continue;
                }
                let fraction = scaled - slot as f64;
                let weight = kernel[slot] + fraction * (kernel[slot + 1] - kernel[slot]);
                sum += weight * f64::from(input[tap.clamp(0, last) as usize]);
                weight_sum += weight;
            }
            if weight_sum != 0.0 {
                (sum / weight_sum) as f32
            } else {
                0.0
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_keeps_its_level_and_its_length() {
        let tone: Vec<f32> = (0..44100)
            .map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / 44100.0).sin())
            .collect();
        for to in [22050.0, 16000.0, 48000.0, 44056.5] {
            let out = resample(&tone, 44100.0, to);
            assert_eq!(out.len(), to as usize);
            let peak = out[1000..out.len() - 1000]
                .iter()
                .fold(0f32, |m, s| m.max(s.abs()));
            assert!((peak - 1.0).abs() < 0.01, "{to}: {peak}");
        }
    }
}
