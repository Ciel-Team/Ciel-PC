//! Beat grids: a constant tempo fitted to beat times, its downbeat, and the bars and
//! phrases a mix lands on. AutoMix's `analysis/beatgrid.ts` and `engine/grid.ts`, with
//! Ciel Desktop's changes (see NOTICE.md).
//
// From AutoMix (https://github.com/heydavidf/automix), Copyright (C) 2026 David Finnegan.
// AGPL-3.0-only: see LICENSE-AGPL and NOTICE.md in this folder.

use std::f64::consts::TAU;

use super::Track;

pub const BEATS_PER_BAR: f64 = 4.0;
pub const BEATS_PER_PHRASE: f64 = 32.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub bpm: f64,
    pub beat: f64,
    /// Where grid beat 0 is (not always a downbeat).
    pub offset: f64,
    /// How far the beats sit from the grid, root mean square, in ms.
    pub residual_ms: f64,
}

/// The period the beats line up on best, searched around their median gap: no beat is
/// numbered, so a gap where a song drops its beat can't throw the count off.
pub fn fit_grid(ticks: &[f64]) -> Option<Fit> {
    let n = ticks.len();
    if n < 8 {
        return None;
    }
    let mut gaps: Vec<f64> = ticks.windows(2).map(|w| w[1] - w[0]).collect();
    gaps.sort_by(f64::total_cmp);
    let median = gaps[gaps.len() / 2];
    if median <= 0.0 {
        return None;
    }
    // (interval, coherence, phase) of the best period so far
    let scan = |best: (f64, f64, f64), lo: f64, hi: f64, steps: u32| {
        (0..=steps).fold(best, |best, k| {
            let candidate = lo + (hi - lo) * f64::from(k) / f64::from(steps);
            let (c, s) = ticks.iter().fold((0.0, 0.0), |(c, s), t| {
                let a = TAU * t / candidate;
                (c + a.cos(), s + a.sin())
            });
            let fit = c.hypot(s) / n as f64;
            if fit > best.1 {
                (candidate, fit, s.atan2(c))
            } else {
                best
            }
        })
    };
    let best = scan((median, -1.0, 0.0), median * 0.96, median * 1.04, 400);
    let step = best.0 * 0.0002;
    let (interval, _, phase) = scan(best, best.0 - step, best.0 + step, 40);
    let offset = (phase / TAU).rem_euclid(1.0) * interval;
    let clip = interval / 4.0;
    let squares: f64 = ticks
        .iter()
        .map(|t| {
            let beats = (t - offset) / interval;
            // JavaScript's Math.round: halves go up.
            let r = clip.min((beats - (beats + 0.5).floor()).abs() * interval);
            r * r
        })
        .sum();
    Some(Fit {
        bpm: 60.0 / interval,
        beat: interval,
        offset,
        residual_ms: (squares / n as f64).sqrt() * 1000.0,
    })
}

/// Folds the tempo into 70 to 180 BPM.
pub fn normalize_tempo(mut fit: Fit) -> Fit {
    while fit.bpm < 70.0 {
        fit.bpm *= 2.0;
        fit.beat /= 2.0;
    }
    while fit.bpm > 180.0 {
        fit.bpm /= 2.0;
        fit.beat *= 2.0;
    }
    fit
}

/// The first downbeat (of four phases, the one with the most kick-drum energy on it)
/// and how clearly it won, 0 to 1.
pub fn find_downbeat(samples: &[f32], rate: f64, beat: f64, offset: f64) -> (f64, f64) {
    // One-pole low-pass at about 150 Hz, squared: the kick drum's energy.
    let alpha = 1.0 - (-TAU * 150.0 / rate).exp();
    let mut y = 0.0f64;
    let low: Vec<f64> = samples
        .iter()
        .map(|s| {
            // Single precision, as the Float32Array it was kept in.
            y = f64::from((y + alpha * (f64::from(*s) - y)) as f32);
            f64::from((y * y) as f32)
        })
        .collect();
    let duration = samples.len() as f64 / rate;
    let window = 0.08;
    let half = (window / 2.0 * rate).round() as usize;
    let (mut scores, mut counts) = ([0.0f64; 4], [0usize; 4]);
    for i in 0.. {
        let t = offset + i as f64 * beat;
        if t + window > duration {
            break;
        }
        let centre = (t * rate).round() as i64;
        let from = (centre - half as i64).max(0) as usize;
        let to = low.len().min((centre + half as i64).max(0) as usize);
        let sum: f64 = low.get(from..to).map_or(0.0, |s| s.iter().sum());
        scores[i % 4] += sum / to.saturating_sub(from).max(1) as f64;
        counts[i % 4] += 1;
    }
    for (score, count) in scores.iter_mut().zip(counts) {
        *score /= count.max(1) as f64;
    }
    let best = (1..4).fold(0, |best, p| if scores[p] > scores[best] { p } else { best });
    let mut sorted = scores;
    sorted.sort_by(|a, b| b.total_cmp(a));
    let confidence = if sorted[0] > 0.0 {
        (sorted[0] - sorted[1]) / sorted[0]
    } else {
        0.0
    };
    let bar = 4.0 * beat;
    let mut first = offset + best as f64 * beat;
    while first - bar >= 0.0 {
        first -= bar;
    }
    (first, confidence)
}

/// A track's grid in the lengths a mix counts in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub beat: f64,
    pub bar: f64,
    pub phrase: f64,
    pub downbeat: f64,
    pub bpm: f64,
}

impl Grid {
    pub fn of(track: &Track) -> Option<Self> {
        let (bpm, beat, downbeat) = (
            track.bpm?,
            track.beat_interval_sec?,
            track.first_downbeat_sec?,
        );
        (bpm > 0.0 && beat > 0.0).then_some(Self {
            beat,
            bar: beat * BEATS_PER_BAR,
            phrase: beat * BEATS_PER_PHRASE,
            downbeat,
            bpm,
        })
    }

    pub fn phrase_at_or_before(&self, t: f64) -> f64 {
        self.downbeat + ((t - self.downbeat) / self.phrase).floor() * self.phrase
    }

    pub fn phrase_at_or_after(&self, t: f64) -> f64 {
        self.downbeat + ((t - self.downbeat) / self.phrase).ceil() * self.phrase
    }

    pub fn downbeat_at_or_after(&self, t: f64) -> f64 {
        self.downbeat + ((t - self.downbeat) / self.bar).ceil() * self.bar
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Beats from `from` to `to` with up to `jitter_ms` of wobble either way.
    fn ticks(bpm: f64, from: f64, to: f64, jitter_ms: f64) -> Vec<f64> {
        let mut seed: i64 = 7;
        let mut out = Vec::new();
        let mut t = from;
        while t < to {
            seed = (seed * 1_103_515_245 + 12345) & 0x7fff_ffff;
            out.push(t + (seed as f64 / f64::from(0x7fff_ffff) * 2.0 - 1.0) * jitter_ms / 1000.0);
            t += 60.0 / bpm;
        }
        out
    }

    #[test]
    fn fits_a_clean_grid_and_holds_it_across_a_breakdown() {
        let fit = normalize_tempo(fit_grid(&ticks(124.0, 0.3, 120.0, 0.0)).unwrap());
        assert!(
            (fit.bpm - 124.0).abs() < 0.005 && fit.residual_ms < 1.0,
            "{fit:?}"
        );
        let mut gap = ticks(123.0, 0.4, 100.0, 0.0);
        gap.extend(
            ticks(123.0, 0.4, 300.0, 0.0)
                .into_iter()
                .filter(|t| *t > 160.0),
        );
        let fit = normalize_tempo(fit_grid(&gap).unwrap());
        assert!(
            (fit.bpm - 123.0).abs() < 0.05 && fit.residual_ms < 2.0,
            "{fit:?}"
        );
        let fit = normalize_tempo(fit_grid(&ticks(115.0, 0.1, 100.0, 23.0)).unwrap());
        assert!(
            (fit.bpm - 115.0).abs() < 0.05 && fit.residual_ms < 20.0,
            "{fit:?}"
        );
        assert!(fit_grid(&[0.0, 0.5, 1.0, 1.5]).is_none());
    }

    #[test]
    fn phrases_and_bars_count_from_the_downbeat() {
        let grid = Grid {
            beat: 0.5,
            bar: 2.0,
            phrase: 16.0,
            downbeat: 1.0,
            bpm: 120.0,
        };
        assert_eq!(grid.phrase_at_or_before(30.0), 17.0);
        assert_eq!(grid.phrase_at_or_after(30.0), 33.0);
        assert_eq!(grid.downbeat_at_or_after(30.0), 31.0);
    }
}
