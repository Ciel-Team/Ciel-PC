//! A song's phrases, and the places to mix in and out of it.
//
// Ported from Orchard (https://github.com/SFG5453/Orchard) by way of Ciel Android.
// Copyright (C) 2026 SFG545 (original Orchard implementation)
// Copyright (C) 2026 Kushagra Singh (BitChord adaptation)
// AGPL-3.0-or-later: combined into Ciel (GPL-3.0) per AGPLv3 section 13, and itself
// still governed by the AGPLv3. See LICENSE-AGPL in this folder.

use super::{Cue, Phrase, Song, envelope::*};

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

/// Intro, outro, phrases and the places to mix in and out.
pub(super) fn structure(envelope: &Envelope, song: &mut Song) {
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
