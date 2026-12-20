//! What the overview of a mix shows: the stretch of each song in it, the beats between,
//! and each song's sound as three bands. Ciel Desktop's `mixOverview.ts`.
//
// Ciel's, on AutoMix's grids. AGPL-3.0-only with the rest of this folder (NOTICE.md).

use std::f64::consts::TAU;

use super::{Grid, LoopPlan, Now, Plan, Style, Track, mix_out_window, plan};
use crate::{Frame, RATE};

const BINS_A_SECOND: f64 = 40.0;
const MOST_BINS: f64 = 3000.0;
const LOW_HZ: f64 = 200.0;
const HIGH_HZ: f64 = 2500.0;
/// How long the filters run before the first bin, to settle.
const WARM_UP_SEC: f64 = 0.05;
/// How tall each band stands at its loudest.
const HEIGHTS: [f32; 3] = [1.0, 0.82, 0.5];
const MOST_MARKS: usize = 256;

/// The stretches being mixed, each in its own song's seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub style: Style,
    pub out: (f64, f64),
    pub inn: (f64, f64),
    /// None in a plain crossfade.
    pub beats: u32,
    /// Where the beats are, from 0 to 1 of the mix.
    pub marks: Vec<f64>,
}

/// The mix under way, else the loop mix that's ready, else the one that would be planned.
/// `out` is the outgoing side of its song; a song not analysed yet is nothing.
pub fn picture(
    out: Option<&Track>,
    inn: Option<&Track>,
    out_seconds: f64,
    bars: f64,
    live: Option<&Plan>,
    looped: Option<&LoopPlan>,
) -> Picture {
    let (style, start, end, from, to) = if let Some(plan) = live {
        of(plan)
    } else if let Some(plan) = looped {
        let (out, inn) = (plan.out.loop_, plan.in_.loop_);
        (Style::Loop, out.0, out.1, inn.0, inn.1)
    } else if let (Some(out), Some(inn)) = (out, inn) {
        let start = Now {
            position: 0.0,
            rate: 1.0,
            ahead: 0.0,
        };
        let mut plan = plan(out, inn, bars, start, false);
        if plan.style == Style::Crossfade {
            plan.mix_out = mix_out_window(out, Some(inn), bars, 1.0).0;
        }
        of(&plan)
    } else {
        // A stand-in until both have been analysed.
        let end = if out_seconds > 0.0 {
            out_seconds
        } else {
            180.0
        };
        (Style::Crossfade, (end - 16.0).max(0.0), end, 0.0, 16.0)
    };
    let grid = out.and_then(Grid::of).filter(|_| style != Style::Crossfade);
    let beat = match looped {
        Some(plan) => plan.out.beat_sec,
        None => grid.map_or(0.0, |grid| grid.beat),
    };
    let span = end - start;
    let beats = match looped {
        Some(plan) => plan.total_bars * 4.0,
        None if beat > 0.0 => span / beat,
        None => 0.0,
    };
    let marks = grid.filter(|_| beat > 0.0).map_or(Vec::new(), |grid| {
        let first = grid.downbeat + ((start - grid.downbeat) / beat).ceil() * beat;
        (0..MOST_MARKS)
            .map(|i| (first + i as f64 * beat - start) / span)
            .take_while(|mark| *mark <= 1.0 + 1e-6)
            .collect()
    });
    Picture {
        style,
        out: (start, end),
        inn: (from, to),
        beats: beats.round() as u32,
        marks,
    }
}

fn of(plan: &Plan) -> (Style, f64, f64, f64, f64) {
    let end = plan.mix_out + plan.duration.max(0.5);
    let to = plan.mix_in + (plan.duration * plan.rate).max(0.5);
    (plan.style, plan.mix_out, end, plan.mix_in, to)
}

/// The lows, middles and highs of `from..to` seconds of a song, as heights from 0 to 1.
pub fn bands(song: &[Frame], from: f64, to: f64) -> Vec<[f32; 3]> {
    let (rate, span) = (f64::from(RATE), to - from);
    if span <= 0.0 {
        return Vec::new();
    }
    let count = (span * BINS_A_SECOND).round().clamp(64.0, MOST_BINS);
    let mut bins = vec![[0.0_f32; 3]; count as usize];
    let follow = |hz: f64| (1.0 - (-TAU * hz / rate).exp()) as f32;
    let (low, high) = (follow(LOW_HZ), follow(HIGH_HZ));
    let (mut l, mut h) = ([0.0_f32; 2], [0.0_f32; 2]);
    let first = ((from - WARM_UP_SEC).max(0.0) * rate) as usize;
    let last = ((to * rate).ceil() as usize).min(song.len());
    for (i, frame) in song.iter().enumerate().take(last).skip(first) {
        let x = (frame[0] + frame[1]) / 2.0;
        l[0] += low * (x - l[0]);
        l[1] += low * (l[0] - l[1]);
        h[0] += high * (x - h[0]);
        h[1] += high * (h[0] - h[1]);
        let bin = ((i as f64 / rate - from) * count / span).floor();
        if bin >= 0.0
            && let Some(bin) = bins.get_mut(bin as usize)
        {
            for (peak, now) in bin.iter_mut().zip([l[1], h[1] - l[1], x - h[1]]) {
                *peak = peak.max(now.abs());
            }
        }
    }
    for (band, height) in HEIGHTS.into_iter().enumerate() {
        let peak = bins.iter().map(|bin| bin[band]).fold(0.0, f32::max);
        if peak > 1e-6 {
            bins.iter_mut().for_each(|bin| bin[band] *= height / peak);
        }
    }
    bins
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(bpm: f64, seconds: f64) -> Track {
        Track {
            bpm: Some(bpm),
            beat_interval_sec: Some(60.0 / bpm),
            first_downbeat_sec: Some(0.5),
            grid_confidence: 0.9,
            ..Track::stub("song", seconds)
        }
    }

    #[test]
    fn a_coming_blend_is_shown_where_it_will_be() {
        let (out, inn) = (song(120.0, 200.0), song(118.0, 200.0));
        let seen = picture(Some(&out), Some(&inn), 200.0, 16.0, None, None);
        assert_eq!((seen.style, seen.beats), (Style::Blend, 64));
        assert!((seen.out.1 - seen.out.0 - 32.0).abs() < 1e-9);
        assert!((seen.inn.1 - seen.inn.0 - 32.0 * 120.0 / 118.0).abs() < 1e-9);
        assert_eq!(seen.marks.len(), 65);
        assert!(seen.marks[0].abs() < 1e-9);
        let window = mix_out_window(&out, Some(&inn), 16.0, 1.0);
        assert_eq!(seen.out, (window.0, window.1));
    }

    #[test]
    fn songs_without_a_beat_cross_over_near_the_end() {
        let (out, inn) = (Track::stub("a", 200.0), song(118.0, 200.0));
        let seen = picture(Some(&out), Some(&inn), 200.0, 16.0, None, None);
        assert_eq!((seen.style, seen.beats), (Style::Crossfade, 0));
        assert_eq!(seen.out, (188.0, 200.0));
        assert!(seen.marks.is_empty());
    }

    #[test]
    fn a_bass_note_is_tallest_in_the_lows() {
        let tone = |hz: f64| -> Vec<Frame> {
            (0..RATE * 2)
                .map(|i| [(TAU * hz * f64::from(i) / f64::from(RATE)).sin() as f32; 2])
                .collect()
        };
        let mut song = tone(60.0);
        song.extend(tone(8000.0));
        let seen = bands(&song, 0.0, 4.0);
        assert_eq!(seen.len(), 160);
        assert!(seen[40][0] > 0.9 && seen[40][2] < 0.1);
        assert!(seen[120][0] < 0.1 && seen[120][2] > 0.4);
    }
}
