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
    // A phrase is 32 beats.
    let phrase_seconds = match song.beat_interval > 0.0 {
        true => song.beat_interval * 32.0,
        false => 16.0,
    };
    let first_downbeat = song.downbeats.first().copied();
    let phrase_start = first_downbeat.unwrap_or(envelope.audible_start);
    song.intro_end_time = intro_end(envelope, &song.downbeats, phrase_start + phrase_seconds);
    song.outro_start_time = outro_start(envelope, song, phrase_seconds);
    let bounds = boundaries(envelope, song, phrase_start, phrase_seconds);
    song.phrases = bounds
        .windows(2)
        .map(|pair| phrase(envelope, song, pair[0], pair[1]))
        .collect();
    song.phrase_boundaries = bounds;
    mix_in(envelope, song, phrase_start);
    song.mix_out_candidates = mix_outs(envelope, song);
}

/// How many level windows make up `seconds`, at least one.
fn windows_in(seconds: f64) -> usize {
    1usize.max((seconds / WINDOW_SECONDS) as usize)
}

/// The intro lasts a phrase, or until the song first gets loud if that is later.
fn intro_end(envelope: &Envelope, downbeats: &[f64], one_phrase_in: f64) -> f64 {
    let levels = &envelope.levels;
    let four_seconds = windows_in(4.0);
    let first = (envelope.audible_start / WINDOW_SECONDS) as usize;
    let loud = (first..)
        .take_while(|at| at + four_seconds <= levels.len())
        .find(|&at| average(levels, at, at + four_seconds) >= envelope.reference * 0.62);
    let raw = one_phrase_in.max(loud.unwrap_or(first) as f64 * WINDOW_SECONDS);
    nearest_downbeat(downbeats, raw, raw)
        .max(envelope.audible_start)
        .min(envelope.content_end.min(48.0))
}

/// Where the song fades for good: the last phrase, or earlier if it drops first.
fn outro_start(envelope: &Envelope, song: &Song, phrase_seconds: f64) -> f64 {
    let levels = &envelope.levels;
    let four_seconds = windows_in(4.0);
    let three_seconds = 1usize.max((3.0 / WINDOW_SECONDS).round() as usize);
    let search_from = song.intro_end_time.max(envelope.content_end * 0.6);
    let quiet = ((search_from / WINDOW_SECONDS) as usize..)
        .take_while(|at| at + four_seconds < levels.len())
        .find(|&at| {
            average(levels, at, at + four_seconds) < envelope.reference * 0.68
                && average(levels, at, levels.len()) < envelope.reference * 0.72
                && !has_quiet_then_recovery(levels, at, three_seconds, envelope.reference)
        });
    let last_phrase = song
        .intro_end_time
        .max(envelope.content_end - phrase_seconds);
    let raw = quiet.map_or(last_phrase, |at| at as f64 * WINDOW_SECONDS);
    nearest_downbeat(&song.downbeats, raw, raw)
        .max(song.intro_end_time)
        .min(envelope.content_end)
}

/// The edges of every phrase, including where the intro ends and the outro starts.
fn boundaries(envelope: &Envelope, song: &Song, start: f64, phrase_seconds: f64) -> Vec<f64> {
    let mut bounds = vec![start];
    let mut time = start + phrase_seconds;
    while time < envelope.content_end {
        bounds.push(time);
        time += phrase_seconds;
    }
    bounds.extend([song.intro_end_time, song.outro_start_time]);
    let end = envelope.content_end;
    if bounds.last().is_none_or(|last| *last < end - 0.05) {
        bounds.push(end);
    }
    bounds.sort_by(f64::total_cmp);
    bounds.dedup_by(|right, left| (*left - *right).abs() < 0.05);
    bounds
}

fn phrase(envelope: &Envelope, song: &Song, start: f64, end: f64) -> Phrase {
    let energy = average(
        &envelope.levels,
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
}

/// Where to bring this song in, how sure that is, and the other places it could be.
fn mix_in(envelope: &Envelope, song: &mut Song, phrase_start: f64) {
    let eight_bars = match song.beat_interval > 0.0 {
        true => phrase_start + song.beat_interval * 32.0,
        false => song.intro_end_time,
    };
    let latest = envelope
        .audible_start
        .max(36f64.min(envelope.content_end * 0.28));
    let target = latest.min(eight_bars);
    song.mix_in_time = downbeat_at_or_before(&song.downbeats, target, target)
        .max(envelope.audible_start)
        .min(latest);
    let cue = (song.mix_in_time / WINDOW_SECONDS) as usize;
    let cue_energy = average(&envelope.levels, cue, cue + windows_in(4.0));
    song.mix_in_confidence = (song.beat_confidence * 0.65
        + (cue_energy / envelope.reference.max(1e-6)).clamp(0.0, 1.0) * 0.35)
        .clamp(0.0, 1.0);
    let cue = |time, score, kind| Cue { time, score, kind };
    let mut found = vec![cue(song.audible_start_time, 0.8, "pickup")];
    if song.mix_in_time > song.audible_start_time + 0.1 {
        found.push(cue(song.mix_in_time, 0.9, "intro_drop"));
    }
    if eight_bars > song.mix_in_time + 0.5 && eight_bars < envelope.content_end * 0.4 {
        let time = downbeat_at_or_before(&song.downbeats, eight_bars, eight_bars);
        found.push(cue(time, 0.95, "main_drop"));
    }
    song.mix_in_candidates = found;
}

/// Where this song could be left.
fn mix_outs(envelope: &Envelope, song: &Song) -> Vec<Cue> {
    let cue = |time, score, kind| Cue { time, score, kind };
    let mut found = Vec::new();
    if song.mix_out_time > 0.0 && song.mix_out_time < envelope.content_end - 1.0 {
        found.push(cue(song.mix_out_time, 0.95, "energy_cliff"));
    }
    found.push(cue(song.outro_start_time, 0.9, "outro_start"));
    found.push(cue(envelope.content_end, 0.75, "content_end"));
    found
}
