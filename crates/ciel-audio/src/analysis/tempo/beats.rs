//! Following the beats: where the first one falls, and each one after it.

use super::{PHASE_SEARCH_SECONDS, sample, vertex};

/// The best of the first `lag` frames to count beats from, and how strong it is.
fn phase(envelope: &[f64], lag: f64, limit: usize) -> (i64, f64) {
    let count = 1i64.max(lag.round() as i64);
    let end = limit.min(envelope.len()) as f64;
    let (mut best, mut best_score) = (0, -1.0);
    for phase in 0..count {
        let (mut score, mut beats) = (0.0, 0);
        let mut position = phase as f64;
        while position < end {
            score += sample(envelope, position);
            beats += 1;
            position += lag;
        }
        score /= f64::from(1.max(beats));
        if score > best_score {
            (best_score, best) = (score, phase);
        }
    }
    (best, best_score)
}

/// Follows the beats from `first`, snapping each to the strongest onset near where it was
/// expected. Also returns the gap it settled on.
fn track(envelope: &[f64], first: f64, start_lag: f64, last_frame: f64) -> (Vec<f64>, Vec<f64>) {
    const PHASE_GAIN: f64 = 0.20;
    const INTERVAL_GAIN: f64 = 0.01;
    let (radius, drift) = (start_lag * 0.25, start_lag * 0.03);
    let end = envelope.len() as f64 - 1.0;
    let (mut beats, mut intervals) = (Vec::new(), Vec::new());
    let (mut position, mut interval) = (first, start_lag);
    while position <= last_frame + 1e-6 {
        beats.push(position.max(0.0));
        let predicted = position + interval;
        if predicted > last_frame + 1e-6 {
            break;
        }
        if predicted + radius < end {
            let (mut best_value, mut best_offset) = (-1.0, 0.0);
            let (low, high) = (
                (predicted - radius).floor() as i64,
                (predicted + radius).ceil() as i64,
            );
            let mut frame = low.max(0);
            while frame <= high && frame < envelope.len() as i64 {
                if envelope[frame as usize] > best_value {
                    (best_value, best_offset) = (envelope[frame as usize], frame as f64);
                }
                frame += 1;
            }
            if best_value > 0.15 {
                let index = best_offset as usize;
                if index > 0 && index + 1 < envelope.len() {
                    best_offset +=
                        vertex(envelope[index - 1], envelope[index], envelope[index + 1]);
                }
                let error = best_offset - predicted;
                position = predicted + PHASE_GAIN * error;
                interval =
                    (interval + INTERVAL_GAIN * error).clamp(start_lag - drift, start_lag + drift);
                intervals.push(interval);
                continue;
            }
        }
        position = predicted;
    }
    (beats, intervals)
}

/// Where the beats fall.
pub(super) struct Grid {
    /// The beat length in frames, as settled on.
    pub lag: f64,
    /// In seconds.
    pub first_beat: f64,
    pub phase_score: f64,
    /// In frames.
    pub beats: Vec<f64>,
}

/// Follows the beats once from the first guess. With enough of them, lays them all out
/// again using the gap found.
pub(super) fn beat_grid(
    envelope: &[f64],
    mut lag: f64,
    frames_per_second: f64,
    duration: f64,
    audible_start: f64,
) -> Grid {
    // The first beat at or just after the music starts.
    let anchor = |phase: i64, lag: f64| {
        let interval = lag / frames_per_second;
        let mut first = phase as f64 / frames_per_second;
        while first + interval < audible_start - 0.15 {
            first += interval;
        }
        while first > audible_start + interval {
            first -= interval;
        }
        first.max(0.0)
    };
    let (mut best_phase, mut phase_score) = phase(
        envelope,
        lag,
        (frames_per_second * PHASE_SEARCH_SECONDS) as usize,
    );
    let mut first_beat = anchor(best_phase, lag);
    let last_frame = duration * frames_per_second;
    let (mut beats, intervals) = track(envelope, first_beat * frames_per_second, lag, last_frame);
    if intervals.len() >= 8 {
        let mut sorted = intervals;
        let middle = sorted.len() / 2;
        let locked = *sorted.select_nth_unstable_by(middle, f64::total_cmp).1;
        if locked > 0.0 {
            lag = locked;
        }
        (best_phase, phase_score) = phase(envelope, lag, envelope.len());
        first_beat = anchor(best_phase, lag);
        beats = track(envelope, first_beat * frames_per_second, lag, last_frame).0;
    }
    Grid {
        lag,
        first_beat,
        phase_score,
        beats,
    }
}
