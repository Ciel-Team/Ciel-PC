//! Ciel Desktop's loop mix: the outgoing song loops instrumental bars near its end, the
//! incoming one comes in on its own instrumental loop, one master tempo ramps from one
//! song's BPM to the other's with both following it beat by beat, then the incoming loop
//! lets go into the rest of its song. A sung word is never looped.
//
// Ciel's, on AutoMix's grids. AGPL-3.0-only with the rest of this folder (NOTICE.md).

use super::{BeatSide, Track, VocalWindow};
use crate::{Frame, RATE};

/// Loop lengths tried, longest first: a 1-bar instrumental loop beats a 4-bar one with a word.
const LOOP_LENGTHS: [u32; 3] = [4, 2, 1];
pub const LOOP_BARS: u32 = 4;
const ENTER_BARS: u32 = 4;
const EXIT_BARS: u32 = 2;
/// Bars after the incoming loop lets go before its song plays on its own again.
pub const SETTLE_BARS: f64 = 2.0;
/// Past this the ramp is heard as a lurch, not a mix.
const MAX_BPM_PER_BAR: f64 = 2.5;
const MIN_RAMP_BARS: u32 = 2;
const MAX_RAMP_BARS: u32 = 24;
/// A vocal-mask frame above this is sung (a clear chorus 0.57-0.71, a soft verse 0.2-0.4,
/// an instrumental break 0.02-0.15).
const VOCAL_ACTIVE: f32 = 0.25;
const MAX_SUNG_SHARE: f64 = 0.03;
const MAX_SUNG_RUN_SEC: f64 = 0.2;
const LYRIC_GUARD_SEC: f64 = 0.3;
const LYRIC_LEAD_SEC: f64 = 0.15;
const LYRIC_TAIL_SEC: f64 = 0.35;
/// A loop quieter than this share of the stretch around it is a breakdown or a fade.
const MIN_LOUDNESS: f64 = 0.6;
pub const OUT_SEARCH_SEC: f64 = 60.0;
pub const IN_SEARCH_SEC: f64 = 45.0;
/// Seconds of each song the decks hold: the search span and room around it.
pub const OUT_REGION_SEC: f64 = OUT_SEARCH_SEC + 5.0;
pub const IN_REGION_SEC: f64 = IN_SEARCH_SEC + 40.0;

/// Where a song is sung, in its seconds, from its synced lyrics.
pub type SungSpans = Vec<(f64, f64)>;

/// The part of a decoded song a deck plays.
#[derive(Clone, Debug, Default)]
pub struct Region {
    /// Where `frames` start in the song.
    pub start_sec: f64,
    /// The whole song's length.
    pub duration: f64,
    pub frames: Vec<Frame>,
}

impl Region {
    pub fn of(song: &[Frame], from: f64, to: f64) -> Self {
        let rate = f64::from(RATE);
        let a = ((from * rate).floor().max(0.0) as usize).min(song.len());
        let b = ((to * rate).ceil() as usize).clamp(a, song.len());
        Self {
            start_sec: a as f64 / rate,
            duration: song.len() as f64 / rate,
            frames: song[a..b].to_vec(),
        }
    }

    /// Loudness of [from, to), every 16th sample of the left side.
    fn rms(&self, from: f64, to: f64) -> f64 {
        let rate = f64::from(RATE);
        let a = ((from - self.start_sec) * rate).floor().max(0.0) as usize;
        let b = (((to - self.start_sec) * rate).floor().max(0.0) as usize).min(self.frames.len());
        let picked: Vec<f64> = self
            .frames
            .get(a..b)
            .unwrap_or_default()
            .iter()
            .step_by(16)
            .map(|f| f64::from(f[0]))
            .collect();
        if picked.is_empty() {
            0.0
        } else {
            (picked.iter().map(|s| s * s).sum::<f64>() / picked.len() as f64).sqrt()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckedBy {
    Lyrics,
    Mask,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LoopPick {
    pub key: String,
    pub loop_: (f64, f64),
    /// In this song's own bars.
    pub bars: u32,
    pub beat_sec: f64,
    pub bpm: f64,
    /// Share of the loop that's sung: 0 when the lyrics vouch for it.
    pub vocal: f64,
    pub checked_by: CheckedBy,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LoopPlan {
    pub out: LoopPick,
    pub in_: LoopPick,
    /// Incoming beats per outgoing beat: 1, or 2 or 0.5 when double or half time is closer.
    pub fold: f64,
    pub enter_bars: u32,
    pub ramp_bars: u32,
    pub exit_bars: f64,
    /// Outgoing bars from the outgoing loop's start to the incoming loop's release.
    pub total_bars: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Span {
    start: f64,
    end: f64,
}

/// The bars to loop on each side, or nothing when there's no loop mix to make.
/// `earliest_out` is the soonest the outgoing loop may start (the playhead and setup).
pub fn plan_loop_mix(
    out: &Track,
    out_region: &Region,
    inn: &Track,
    in_region: &Region,
    earliest_out: f64,
    sung_out: Option<&SungSpans>,
    sung_in: Option<&SungSpans>,
) -> Option<LoopPlan> {
    let (out_beat, out_down) = (out.beat_interval_sec?, out.first_downbeat_sec?);
    let (in_beat, in_down) = (inn.beat_interval_sec?, inn.first_downbeat_sec?);
    out.bpm?;
    inn.bpm?;
    // A music video's audio rarely matches its lyrics' timing: nothing can vouch for its bars.
    if out.music_video || inn.music_video {
        return None;
    }
    let (out_bar, in_bar) = (out_beat * 4.0, in_beat * 4.0);
    let out_end = (out.duration_sec - 0.5).min(out_region.duration - 0.1);
    let out_first = earliest_out.max(out.duration_sec - OUT_SEARCH_SEC);
    let out_pick = first_clean(
        |bars| {
            let mut loops = loops_between(
                out.tail_beats.as_ref(),
                out_down,
                out_bar,
                out_first,
                out_end,
                bars,
            );
            loops.reverse();
            loops
        },
        out_region,
        &out.vocals,
        sung_out,
        out_beat,
    )?;
    let in_end = (IN_SEARCH_SEC + f64::from(LOOP_BARS) * in_bar).min(in_region.duration - 20.0);
    let in_pick = first_clean(
        |bars| loops_between(inn.head_beats.as_ref(), in_down, in_bar, 0.0, in_end, bars),
        in_region,
        &inn.vocals,
        sung_in,
        in_beat,
    )?;
    // a loop's own length is its tempo: its beats exactly, bar line to bar line
    let out_beat = (out_pick.0.end - out_pick.0.start) / f64::from(out_pick.1 * 4);
    let in_beat = (in_pick.0.end - in_pick.0.start) / f64::from(in_pick.1 * 4);
    let (out_bpm, in_bpm) = (60.0 / out_beat, 60.0 / in_beat);
    let fold = [2.0, 0.5].into_iter().fold(1.0, |best: f64, f: f64| {
        if (in_bpm / f / out_bpm).ln().abs() < (in_bpm / best / out_bpm).ln().abs() {
            f
        } else {
            best
        }
    });
    let target = in_bpm / fold;
    let ramp_bars = (((target - out_bpm).abs() / MAX_BPM_PER_BAR).ceil() as u32)
        .clamp(MIN_RAMP_BARS, MAX_RAMP_BARS);
    // the incoming loop lets go only at its own loop boundary
    let in_loop_out_bars = f64::from(in_pick.1) / fold;
    let total_bars = (f64::from(ENTER_BARS + ramp_bars + EXIT_BARS) / in_loop_out_bars).ceil()
        * in_loop_out_bars;
    let pick = |track: &Track,
                (span, bars, vocal, checked_by): (Span, u32, f64, CheckedBy),
                beat_sec: f64,
                bpm: f64| LoopPick {
        key: track.key.clone(),
        loop_: (span.start, span.end),
        bars,
        beat_sec,
        bpm,
        vocal,
        checked_by,
    };
    Some(LoopPlan {
        out: pick(out, out_pick, out_beat, out_bpm),
        in_: pick(inn, in_pick, in_beat, in_bpm),
        fold,
        enter_bars: ENTER_BARS,
        ramp_bars,
        exit_bars: total_bars - f64::from(ENTER_BARS + ramp_bars),
        total_bars,
    })
}

/// `bars`-bar loops lying in [from, to]: from the model's beat 1 to its beat 1 `bars` bars
/// on, so the seam is the music's own bar line; else on the constant grid.
fn loops_between(
    side: Option<&BeatSide>,
    anchor: f64,
    bar: f64,
    from: f64,
    to: f64,
    bars: u32,
) -> Vec<Span> {
    let mut loops = Vec::new();
    if let Some(side) = side.filter(|s| s.downbeats.len() > bars as usize) {
        let beat = 60.0 / side.bpm;
        let downs = &side.downbeats;
        for &start in downs.iter().filter(|d| **d >= from) {
            let target = start + f64::from(bars * 4) * beat;
            let end = downs.iter().copied().fold(downs[0], |best, d| {
                if (d - target).abs() < (best - target).abs() {
                    d
                } else {
                    best
                }
            });
            // a missed or doubled downbeat shows as an end far from `bars` bars on
            if (end - target).abs() <= beat / 4.0 && end <= to {
                loops.push(Span { start, end });
            }
        }
        if !loops.is_empty() {
            return loops;
        }
    }
    if to < from {
        return loops;
    }
    let length = f64::from(bars) * bar;
    let mut t = anchor + ((from - anchor) / bar).ceil() * bar;
    while t + length <= to {
        loops.push(Span {
            start: t,
            end: t + length,
        });
        t += bar;
    }
    loops
}

/// The first loop (in the order given) that is instrumental and grooves, trying 4 bars,
/// then 2, then 1.
fn first_clean(
    candidates: impl Fn(u32) -> Vec<Span>,
    region: &Region,
    vocals: &[VocalWindow],
    sung: Option<&SungSpans>,
    beat_sec: f64,
) -> Option<(Span, u32, f64, CheckedBy)> {
    for bars in LOOP_LENGTHS {
        let loops = candidates(bars);
        if loops.is_empty() {
            continue;
        }
        // the quietest bar against the stretch's own: no fade-out tail, no breakdown
        let loudness = |l: &Span| {
            let part = (l.end - l.start) / f64::from(bars);
            (0..bars)
                .map(|b| {
                    region.rms(
                        l.start + f64::from(b) * part,
                        l.start + f64::from(b + 1) * part,
                    )
                })
                .fold(f64::INFINITY, f64::min)
        };
        let louds: Vec<f64> = loops.iter().map(loudness).collect();
        let mut sorted = louds.clone();
        sorted.sort_by(f64::total_cmp);
        let typical = sorted
            .get((louds.len() as f64 * 0.6) as usize)
            .copied()
            .unwrap_or(0.0);
        for (l, loud) in loops.iter().zip(&louds) {
            if *loud < typical * MIN_LOUDNESS || *loud <= 0.01 {
                continue;
            }
            if let Some(sung) = sung {
                let from = l.start - LYRIC_GUARD_SEC;
                if sung.iter().any(|(a, b)| *a < l.end && *b > from) {
                    continue;
                }
                return Some((*l, bars, 0.0, CheckedBy::Lyrics));
            }
            match mask_stats(vocals, l.start - beat_sec, l.end) {
                Some((share, run)) if share <= MAX_SUNG_SHARE && run <= MAX_SUNG_RUN_SEC => {
                    return Some((*l, bars, share, CheckedBy::Mask));
                }
                _ => {}
            }
        }
    }
    None
}

/// How much of [from, to) the vocal mask calls sung and its longest sung run in seconds;
/// nothing when the windows cover under 80% of it.
pub fn mask_stats(windows: &[VocalWindow], from: f64, to: f64) -> Option<(f64, f64)> {
    let (mut sung, mut n, mut covered, mut run, mut longest, mut fps) =
        (0usize, 0usize, 0.0, 0usize, 0usize, 1.0);
    for w in windows {
        let a = ((from - w.start_sec) * w.fps).ceil().max(0.0) as usize;
        let b = (((to - w.start_sec) * w.fps).floor().max(0.0) as usize).min(w.curve.len());
        for value in w.curve.get(a..b).unwrap_or_default() {
            n += 1;
            if *value > VOCAL_ACTIVE {
                sung += 1;
                run += 1;
                longest = longest.max(run);
            } else {
                run = 0;
            }
        }
        if b > a {
            covered += (b - a) as f64 / w.fps;
            fps = w.fps;
        }
    }
    (n > 0 && covered >= (to - from) * 0.8).then(|| (sung as f64 / n as f64, longest as f64 / fps))
}

/// A synced line, for `sung_spans`.
pub struct Line {
    pub time_ms: u64,
    pub end_ms: Option<u64>,
    pub blank: bool,
}

/// A song's sung stretches from its synced lines, padded for breath and reverb. A line
/// with no end is taken as sung until the next (at most 10 s).
pub fn sung_spans(lines: &[Line]) -> SungSpans {
    let mut sorted: Vec<&Line> = lines.iter().collect();
    sorted.sort_by_key(|l| l.time_ms);
    sorted
        .iter()
        .enumerate()
        .filter(|(_, l)| !l.blank)
        .map(|(i, l)| {
            let start = l.time_ms as f64 / 1000.0;
            let next = sorted[i + 1..]
                .iter()
                .find(|n| n.time_ms > l.time_ms)
                .map(|n| n.time_ms);
            let end = match l.end_ms {
                Some(end) if end > l.time_ms => end as f64 / 1000.0,
                _ => (start + 10.0).min(next.unwrap_or(l.time_ms + 10_000) as f64 / 1000.0),
            };
            (start - LYRIC_LEAD_SEC, end + LYRIC_TAIL_SEC)
        })
        .collect()
}

/// A plan on the clock, in seconds from when the outgoing song reaches its loop.
#[derive(Clone, Debug, PartialEq)]
pub struct LoopTimes {
    /// Beat k of the mix, in outgoing beats.
    pub beats: Vec<f64>,
    /// Middle of the ramp: the app moves to the incoming song.
    pub handoff: f64,
    pub release: f64,
    /// The incoming song plays on its own from here, at `element_track_time`.
    pub element: f64,
    pub element_track_time: f64,
}

impl LoopPlan {
    fn beat_count(&self) -> usize {
        (self.total_bars * 4.0).round() as usize
    }

    fn ramp(&self) -> (usize, usize) {
        let from = (self.enter_bars * 4) as usize;
        (from, from + (self.ramp_bars * 4) as usize)
    }

    /// The master tempo over outgoing beat `k`.
    pub fn tempo(&self, k: usize) -> f64 {
        let (from, to) = self.ramp();
        let target = self.in_.bpm / self.fold;
        match k {
            k if k < from => self.out.bpm,
            k if k >= to => target,
            k => {
                self.out.bpm
                    + (target - self.out.bpm) * ((k - from) as f64 + 0.5) / (to - from) as f64
            }
        }
    }

    pub fn times(&self) -> LoopTimes {
        let beats = self.beat_count();
        let settle = (SETTLE_BARS * 4.0 / self.fold).round() as usize;
        let mut times = vec![0.0];
        for k in 0..beats + settle {
            times.push(times[k] + 60.0 / self.tempo(k));
        }
        let (release, element) = (times[beats], times[beats + settle]);
        let (from, to) = self.ramp();
        LoopTimes {
            handoff: times[(from + to).div_ceil(2)],
            release,
            element,
            element_track_time: self.in_.loop_.1 + (element - release),
            beats: times,
        }
    }

    /// Where a side is in its song at `t` seconds into the mix: looping and following the
    /// tempo; nothing where that side isn't playing from its loop.
    pub fn position(&self, times: &LoopTimes, outgoing: bool, t: f64) -> Option<f64> {
        if t < 0.0 {
            return None;
        }
        if t >= times.release {
            return (!outgoing).then(|| self.in_.loop_.1 + (t - times.release));
        }
        let bt = &times.beats;
        let k = bt.partition_point(|b| *b <= t).saturating_sub(1);
        let fraction = ((t - bt[k]) / (bt[k + 1] - bt[k])).min(1.0);
        if outgoing {
            let beats = (self.out.bars * 4) as usize;
            Some(self.out.loop_.0 + ((k % beats) as f64 + fraction) * self.out.beat_sec)
        } else {
            let beats = f64::from(self.in_.bars * 4);
            Some(
                self.in_.loop_.0
                    + ((k as f64 * self.fold) % beats + fraction * self.fold) * self.in_.beat_sec,
            )
        }
    }

    /// Where the outgoing (and incoming) loop starts beat `k`, and its speed over it.
    pub fn beat_input(&self, outgoing: bool, k: usize) -> (f64, f64) {
        let tempo = self.tempo(k);
        if outgoing {
            let beats = (self.out.bars * 4) as usize;
            (
                self.out.loop_.0 + (k % beats) as f64 * self.out.beat_sec,
                tempo * self.out.beat_sec / 60.0,
            )
        } else {
            let beats = f64::from(self.in_.bars * 4);
            let per_beat = self.fold * self.in_.beat_sec;
            (
                self.in_.loop_.0 + (k as f64 * self.fold) % beats * self.in_.beat_sec,
                tempo * per_beat / 60.0,
            )
        }
    }
}

#[cfg(test)]
mod tests;
