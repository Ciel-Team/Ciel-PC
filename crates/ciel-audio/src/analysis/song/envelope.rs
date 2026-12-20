//! How loud a song is as it goes, where its sound starts and ends, and where it drops away.
//
// Ported from Orchard (https://github.com/SFG5453/Orchard) by way of Ciel Android.
// Copyright (C) 2026 SFG545 (original Orchard implementation)
// Copyright (C) 2026 Kushagra Singh (BitChord adaptation)
// AGPL-3.0-or-later: combined into Ciel (GPL-3.0) per AGPLv3 section 13, and itself
// still governed by the AGPLv3. See LICENSE-AGPL in this folder.

pub(super) const WINDOW_SECONDS: f64 = 0.25;

pub(super) struct Envelope {
    pub noise_floor: f64,
    pub reference: f64,
    pub threshold: f64,
    pub audible_start: f64,
    pub pickup_confidence: f64,
    pub content_end: f64,
    pub levels: Vec<f64>,
}

pub(super) fn to_db(value: f64) -> f64 {
    if value > 1e-9 {
        20.0 * value.log10()
    } else {
        -70.0
    }
}

pub(super) fn percentile(values: &[f64], ratio: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut values = values.to_vec();
    let index = (ratio.clamp(0.0, 1.0) * (values.len() - 1) as f64) as usize;
    *values.select_nth_unstable_by(index, f64::total_cmp).1
}

pub(super) fn average(values: &[f64], start: usize, end: usize) -> f64 {
    let start = start.min(values.len());
    let end = end.max(start).min(values.len());
    if start == end {
        return 0.0;
    }
    values[start..end].iter().sum::<f64>() / (end - start) as f64
}

/// Root-mean-square levels over windows. The squares are single precision, as there.
pub(super) fn levels(samples: &[f32], size: usize) -> Vec<f64> {
    samples
        .chunks(size)
        .map(|chunk| {
            let sum: f64 = chunk.iter().map(|s| f64::from(s * s)).sum();
            (sum / chunk.len().max(1) as f64).sqrt()
        })
        .collect()
}

pub(super) fn has_material_recovery(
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

pub(super) fn has_quiet_then_recovery(
    levels: &[f64],
    start: usize,
    sustain: usize,
    reference: f64,
) -> bool {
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

pub(super) fn envelope(samples: &[f32], rate: f64, duration: f64) -> Envelope {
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
pub(super) fn mix_out_time(samples: &[f32], rate: f64, duration: f64, envelope: &Envelope) -> f64 {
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
