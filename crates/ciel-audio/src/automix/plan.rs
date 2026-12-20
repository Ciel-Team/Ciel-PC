//! How one song goes into the next: AutoMix's transition scheduler with Ciel Desktop's
//! filter mix, as plain decisions in each song's own seconds. `Blend` plays them.
//
// From AutoMix (https://github.com/heydavidf/automix), Copyright (C) 2026 David Finnegan.
// AGPL-3.0-only: see LICENSE-AGPL and NOTICE.md in this folder.

use super::{Grid, Track, grid::BEATS_PER_BAR};

/// Under this a beat lock is more likely confidently wrong than right.
pub const MIN_GRID_CONFIDENCE: f64 = 0.2;
const KILL_DB: f32 = -12.0;
const SHORT_BLEND_KILL_DB: f32 = -6.0;
const FULL_SWAP_MIN_BARS: f64 = 8.0;
const MAX_SLOW_DOWN: f64 = 0.1;
const MAX_SPEED_UP: f64 = 0.25;
/// A filter mix is at most this many outgoing bars (the phone's DJ_FILTER).
const FILTER_MAX_BARS: f64 = 8.0;
const FALLBACK_SEC: f64 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// AutoMix's beatmatch.
    Blend,
    /// The phone's DJ_FILTER, for a pair that can't be beatmatched.
    Filter,
    /// AutoMix's fallback: no grid to go on.
    Crossfade,
    /// Ciel Desktop's loop mix (see `loops`).
    Loop,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub style: Style,
    /// Where the outgoing song is when the mix starts.
    pub mix_out: f64,
    /// Where the incoming song starts.
    pub mix_in: f64,
    /// How long the mix lasts, in seconds heard.
    pub duration: f64,
    /// The incoming song's speed while mixing; it glides back to 1 after.
    pub rate: f64,
    /// How deep the bass is cut while the two cross.
    pub swap_db: f32,
    /// One outgoing bar, in seconds heard: how long the bass swap takes.
    pub bar: f64,
    /// Why the pair wasn't beatmatched.
    pub reason: Option<String>,
}

/// Where the outgoing song is now, in its seconds, and the soonest a mix may start.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    pub position: f64,
    /// The outgoing song's speed (1 unless it's still gliding back from a mix).
    pub rate: f64,
    /// Seconds from now before anything can be changed.
    pub ahead: f64,
}

impl Now {
    fn earliest(&self) -> f64 {
        self.position + (self.ahead + 0.1) * self.rate
    }
}

/// The bar count asked for is a most: weaker grids get shorter blends.
pub fn effective_blend_bars(requested: f64, from: f64, to: f64) -> f64 {
    match from.min(to) {
        c if c >= 0.6 => requested,
        c if c >= 0.45 => requested.min(8.0),
        _ => requested.min(4.0),
    }
}

/// The incoming song slowed at most 10% or sped up at most 25% (Ciel's limits).
pub fn stretch_allowed(rate: f64) -> bool {
    if rate >= 1.0 {
        rate - 1.0 <= MAX_SPEED_UP
    } else {
        1.0 - rate <= MAX_SLOW_DOWN
    }
}

/// Half or double time, whichever keeps the stretch nearest 1.
fn folded(raw: f64) -> f64 {
    [raw / 2.0, raw * 2.0].into_iter().fold(raw, |best, r| {
        if (r - 1.0).abs() < (best - 1.0).abs() {
            r
        } else {
            best
        }
    })
}

fn usable(track: &Track) -> Option<Grid> {
    Grid::of(track).filter(|_| track.grid_confidence >= MIN_GRID_CONFIDENCE)
}

/// The bars this pair will be mixed over, so the mix-out is timed for the same length.
pub fn planned_bars(requested: f64, from: &Track, to: Option<&Track>, out_rate: f64) -> f64 {
    let Some(to) = to else {
        return effective_blend_bars(requested, from.grid_confidence, 1.0);
    };
    let (Some(from_grid), Some(to_grid)) = (Grid::of(from), usable(to)) else {
        return requested.min(FILTER_MAX_BARS);
    };
    if !stretch_allowed(folded(from_grid.bpm * out_rate / to_grid.bpm)) {
        return requested.min(FILTER_MAX_BARS);
    }
    effective_blend_bars(requested, from.grid_confidence, to.grid_confidence)
}

/// Where the mix out of `from` starts and ends in its own seconds, and its beat heard,
/// for the seek bar and for knowing when to schedule it.
pub fn mix_out_window(
    from: &Track,
    to: Option<&Track>,
    requested: f64,
    out_rate: f64,
) -> (f64, f64, Option<f64>) {
    let Some(grid) = usable(from) else {
        let target = (from.outro_start_sec.unwrap_or(from.duration_sec) - FALLBACK_SEC).max(0.0);
        return (target, target + FALLBACK_SEC, None);
    };
    let bars = planned_bars(requested, from, to, out_rate);
    let input = bars * BEATS_PER_BAR * 60.0 / (grid.bpm * out_rate) * out_rate;
    let start = natural_mix_out(from, &grid, input);
    (start, start + input, Some(grid.beat / out_rate))
}

fn natural_mix_out(from: &Track, grid: &Grid, input: f64) -> f64 {
    let outro = from.outro_start_sec.unwrap_or(from.duration_sec);
    grid.phrase_at_or_before(outro - input)
        .min(grid.phrase_at_or_before(from.duration_sec - input - grid.bar))
}

/// The mix from `from` (as the outgoing side sees it) into `to`. `force` starts at the
/// outgoing song's next downbeat instead of its natural point.
pub fn plan(from: &Track, to: &Track, requested: f64, now: Now, force: bool) -> Plan {
    let Some(from_grid) = usable(from) else {
        return fallback(to, now, Some("this song has no beat grid at its end"));
    };
    let Some(to_grid) = usable(to) else {
        return filter(
            from,
            to,
            &from_grid,
            None,
            requested,
            now,
            force,
            "next song has no beat grid",
        );
    };
    let bpm = from_grid.bpm * now.rate;
    let rate = folded(bpm / to_grid.bpm);
    if !stretch_allowed(rate) {
        let reason = format!("tempos {}% apart", ((rate - 1.0).abs() * 100.0).round());
        return filter(
            from,
            to,
            &from_grid,
            Some(&to_grid),
            requested,
            now,
            force,
            &reason,
        );
    }
    let bars = effective_blend_bars(requested, from.grid_confidence, to.grid_confidence);
    let duration = bars * BEATS_PER_BAR * 60.0 / bpm;
    let input = duration * now.rate;
    let Some(mix_out) = mix_out_point(from, &from_grid, input, now, force) else {
        return fallback(to, now, None);
    };
    let full = to_grid.phrase_at_or_after(to.intro_end_sec.unwrap_or(0.0).max(to_grid.downbeat));
    let mix_in = (full - duration * rate).max(to_grid.downbeat);
    Plan {
        style: Style::Blend,
        mix_out,
        mix_in,
        duration,
        rate,
        swap_db: if bars >= FULL_SWAP_MIN_BARS {
            KILL_DB
        } else {
            SHORT_BLEND_KILL_DB
        },
        bar: from_grid.bar / now.rate,
        reason: None,
    }
}

/// The phrase before the outro (or the next one when that's passed), else the next downbeat.
fn mix_out_point(from: &Track, grid: &Grid, input: f64, now: Now, force: bool) -> Option<f64> {
    let earliest = now.earliest();
    let mut point = if force {
        grid.downbeat_at_or_after(earliest)
    } else {
        let natural = natural_mix_out(from, grid, input);
        if natural < now.position {
            grid.phrase_at_or_after(earliest)
        } else {
            natural
        }
    };
    if point < earliest {
        point = grid.downbeat_at_or_after(earliest);
    }
    point.is_finite().then_some(point)
}

/// Ciel's filter mix: the incoming song from its own downbeat at its own tempo, low-passed
/// and opening, the outgoing one draining through a rising high-pass, the bass handed
/// over in one bar at the middle.
#[allow(clippy::too_many_arguments)]
fn filter(
    from: &Track,
    to: &Track,
    from_grid: &Grid,
    to_grid: Option<&Grid>,
    requested: f64,
    now: Now,
    force: bool,
    reason: &str,
) -> Plan {
    let bar = from_grid.bar / now.rate;
    let mut bars = requested.min(FILTER_MAX_BARS);
    let Some(mix_out) = mix_out_point(from, from_grid, bars * bar * now.rate, now, force) else {
        return fallback(to, now, Some(reason));
    };
    // never past the outgoing song's end: as many bars as still fit
    let room = from.duration_sec - 0.3 - mix_out;
    if bars * bar * now.rate > room {
        bars = (room / from_grid.bar).floor().max(1.0);
    }
    Plan {
        style: Style::Filter,
        mix_out,
        mix_in: to_grid.map_or_else(|| to.intro_end_sec.unwrap_or(0.0).min(1.0), |g| g.downbeat),
        duration: bars * bar,
        rate: 1.0,
        swap_db: KILL_DB,
        bar,
        reason: Some(reason.to_owned()),
    }
}

fn fallback(to: &Track, now: Now, reason: Option<&str>) -> Plan {
    Plan {
        style: Style::Crossfade,
        mix_out: now.earliest(),
        mix_in: to.intro_end_sec.unwrap_or(0.0),
        duration: FALLBACK_SEC,
        rate: 1.0,
        swap_db: 0.0,
        bar: 0.0,
        reason: reason.map(str::to_owned),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn song(key: &str, bpm: f64, confidence: f64, duration: f64) -> Track {
        Track {
            key: key.into(),
            duration_sec: duration,
            bpm: Some(bpm),
            beat_interval_sec: Some(60.0 / bpm),
            first_downbeat_sec: Some(0.5),
            grid_confidence: confidence,
            intro_end_sec: Some(20.0),
            outro_start_sec: Some(duration - 30.0),
            ..Track::default()
        }
    }

    const NOW: Now = Now {
        position: 60.0,
        rate: 1.0,
        ahead: 0.2,
    };

    #[test]
    fn close_tempos_blend_on_a_phrase_before_the_outro() {
        let (a, b) = (song("a", 124.0, 0.9, 240.0), song("b", 120.0, 0.9, 200.0));
        let plan = plan(&a, &b, 16.0, NOW, false);
        assert_eq!(plan.style, Style::Blend);
        let beat = 60.0 / 124.0;
        assert!((plan.duration - 64.0 * beat).abs() < 1e-9);
        // a whole number of phrases from the downbeat, and done before the outro starts
        let phrases = (plan.mix_out - 0.5) / (32.0 * beat);
        assert!((phrases - phrases.round()).abs() < 1e-9 && plan.mix_out + plan.duration <= 210.0);
        assert!((plan.rate - 124.0 / 120.0).abs() < 1e-9);
        assert_eq!(plan.swap_db, KILL_DB);
        // the incoming song reaches its first full phrase after its intro as the blend ends
        let in_beat = 0.5;
        assert!(
            (plan.mix_in + plan.duration * plan.rate - (0.5 + 2.0 * 32.0 * in_beat)).abs() < 1e-9
        );
    }

    #[test]
    fn far_tempos_and_missing_grids_get_the_other_mixes() {
        let a = song("a", 128.0, 0.9, 240.0);
        let slow = song("b", 90.0, 0.9, 200.0);
        let filtered = plan(&a, &slow, 16.0, NOW, false);
        assert_eq!((filtered.style, filtered.rate), (Style::Filter, 1.0));
        assert!((filtered.duration - 8.0 * 4.0 * 60.0 / 128.0).abs() < 1e-9);
        assert_eq!(filtered.reason.as_deref(), Some("tempos 29% apart"));
        let half = song("c", 64.0, 0.9, 200.0);
        assert_eq!(plan(&a, &half, 16.0, NOW, false).style, Style::Blend);
        let weak = song("d", 128.0, 0.1, 200.0);
        assert_eq!(plan(&weak, &a, 16.0, NOW, false).style, Style::Crossfade);
        assert_eq!(plan(&a, &weak, 16.0, NOW, false).style, Style::Filter);
        assert_eq!(effective_blend_bars(16.0, 0.5, 0.9), 8.0);
        assert_eq!(planned_bars(16.0, &a, Some(&slow), 1.0), 8.0);
    }

    #[test]
    fn too_late_for_the_natural_point_goes_at_the_next_phrase() {
        let (a, b) = (song("a", 120.0, 0.9, 240.0), song("b", 120.0, 0.9, 200.0));
        let late = Now {
            position: 200.0,
            rate: 1.0,
            ahead: 0.2,
        };
        let plan = plan(&a, &b, 16.0, late, false);
        assert!((plan.mix_out - 208.5).abs() < 1e-9, "{plan:?}");
        let forced = super::plan(
            &a,
            &b,
            16.0,
            Now {
                position: 100.0,
                ..late
            },
            true,
        );
        assert!((forced.mix_out - 100.5).abs() < 1e-9, "{forced:?}");
    }
}
