//! What AutoMix knows about a song, and finding it out: AutoMix's `TrackAnalysis`, made as
//! Ciel Desktop made it, with Ciel Android's analyser where Essentia was.
//
// From AutoMix (https://github.com/heydavidf/automix), Copyright (C) 2026 David Finnegan.
// AGPL-3.0-only: see LICENSE-AGPL and NOTICE.md in this folder.

use serde::{Deserialize, Serialize};

use super::grid::{find_downbeat, fit_grid, normalize_tempo};
use crate::{
    Frame, RATE,
    analysis::{self, VOCAL_FPS, VOCAL_WINDOW_SEC, beats, resample::resample, tempo, vocal_curve},
};

/// 9: Android's analyser in place of Essentia (8 was Ciel Desktop's last).
pub const ANALYSIS_VERSION: u32 = 9;
/// The analyser's rate, as on the phone.
const RATE_ANALYSED: f64 = 11025.0;
/// The mix-in grid is fitted to this much of the opening.
const HEAD_SEC: f64 = 100.0;
/// The mix-out grid to this much of the end (a 32-bar blend at 90 BPM is 85 s).
const TAIL_SEC: f64 = 120.0;
/// Beat This! runs over this much of the opening and of the end: two model chunks.
const BEAT_WINDOW_SEC: f64 = 59.0;
/// The residual a steady beat still shows from an 11.6 ms hop.
const TICK_JITTER_MS: f64 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Camelot {
    /// 1 to 12.
    pub num: u8,
    /// A minor, B major.
    pub letter: char,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalGrid {
    pub bpm: f64,
    pub beat_interval_sec: f64,
    pub first_downbeat_sec: f64,
    pub grid_confidence: f64,
}

/// Beat This!'s beats over one window, on the song's clock.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BeatSide {
    pub beats: Vec<f64>,
    pub downbeats: Vec<f64>,
    pub bpm: f64,
    /// The phone's scale: 0.35 to 0.95, beatmatchable from 0.55.
    pub confidence: f64,
}

/// The vocal curve over one window: `curve[i]` is at `start_sec + i / fps`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VocalWindow {
    pub start_sec: f64,
    pub fps: f64,
    pub curve: Vec<f32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub key: String,
    pub duration_sec: f64,
    /// The grid over the opening, where the song is mixed in; `tail_grid` is where it's
    /// mixed out. A breakdown that comes back on another phase can't break either.
    pub bpm: Option<f64>,
    pub beat_interval_sec: Option<f64>,
    pub first_downbeat_sec: Option<f64>,
    /// 0 to 1; under `MIN_GRID_CONFIDENCE` a mix doesn't trust it.
    pub grid_confidence: f64,
    pub camelot: Option<Camelot>,
    pub key_name: Option<String>,
    pub key_confidence: f64,
    pub energy: f64,
    pub energy_curve: Vec<f64>,
    pub intro_end_sec: Option<f64>,
    pub outro_start_sec: Option<f64>,
    /// `None` when the end wasn't analysed apart from the opening; `Some(None)` when no
    /// beat was found there.
    pub tail_grid: Option<Option<LocalGrid>>,
    pub head_beats: Option<BeatSide>,
    pub tail_beats: Option<BeatSide>,
    /// YouTube serves a music video, whose audio rarely matches the album cut's lyrics.
    pub music_video: bool,
    pub vocals: Vec<VocalWindow>,
    pub analysis_version: u32,
}

impl Track {
    /// A song not analysed yet: no grid, so a mix falls back to a plain crossfade.
    pub fn stub(key: &str, duration_sec: f64) -> Self {
        Self {
            key: key.to_owned(),
            duration_sec,
            energy: 0.5,
            ..Self::default()
        }
    }

    /// The song as the outgoing side of a mix sees it: its tail grid in place of its head's.
    pub fn as_outgoing(&self) -> Self {
        let mut out = self.clone();
        if let Some(tail) = &self.tail_grid {
            out.beat_interval_sec = tail.as_ref().map(|g| g.beat_interval_sec);
            out.first_downbeat_sec = tail.as_ref().map(|g| g.first_downbeat_sec);
            out.grid_confidence = tail.as_ref().map_or(0.0, |g| g.grid_confidence);
            if let Some(g) = tail {
                out.bpm = Some(g.bpm);
            }
        }
        out
    }
}

/// Everything about a whole song at Ciel's rate: about a second of work a minute.
pub fn analyse(key: &str, frames: &[Frame], music_video: bool) -> Track {
    let rate = f64::from(RATE);
    let duration = frames.len() as f64 / rate;
    let mono: Vec<f32> = frames.iter().map(|[l, r]| (l + r) * 0.5).collect();
    let low = resample(&mono, rate, RATE_ANALYSED);
    let song = analysis::analyse(&low, RATE_ANALYSED, duration);
    let head = rhythm_grid(&low, 0.0, duration.min(HEAD_SEC), song.audible_start_time);
    let tail = if duration > HEAD_SEC {
        rhythm_grid(
            &low,
            (duration - TAIL_SEC).max(0.0),
            duration,
            song.audible_start_time,
        )
    } else {
        head.clone()
    };
    let camelot = camelot_of(&song.key);
    let mut track = Track {
        key: key.to_owned(),
        duration_sec: duration,
        bpm: head.as_ref().or(tail.as_ref()).map(|g| g.bpm),
        beat_interval_sec: head.as_ref().map(|g| g.beat_interval_sec),
        first_downbeat_sec: head.as_ref().map(|g| g.first_downbeat_sec),
        grid_confidence: head.as_ref().map_or(0.0, |g| g.grid_confidence),
        camelot,
        key_name: (!song.key.is_empty()).then(|| song.key.clone()),
        key_confidence: song.key_confidence,
        tail_grid: Some(tail.clone()),
        music_video,
        analysis_version: ANALYSIS_VERSION,
        ..Track::default()
    };
    let beat = track
        .beat_interval_sec
        .or(tail.as_ref().map(|g| g.beat_interval_sec));
    let window = beat.map_or(4.0, |b| b * 16.0);
    track.energy_curve = energy_curve(&low, RATE_ANALYSED, window);
    let (intro, outro) = intro_outro(&track.energy_curve, window, duration);
    (track.intro_end_sec, track.outro_start_sec) = (Some(intro), Some(outro));
    track.energy = track.energy_curve.iter().sum::<f64>() / track.energy_curve.len().max(1) as f64;
    models(&mut track, frames, &mono);
    track
}

/// Ciel Desktop's rhythm step over [from, to): the analyser's beats there, the
/// phase-coherence grid through them, its downbeat and how far to trust it.
fn rhythm_grid(samples: &[f32], from: f64, to: f64, audible: f64) -> Option<LocalGrid> {
    let slice = &samples[((from * RATE_ANALYSED).round() as usize).min(samples.len())
        ..((to * RATE_ANALYSED).round() as usize).min(samples.len())];
    let found = tempo(slice, RATE_ANALYSED, to - from, (audible - from).max(0.0))?;
    let fit = normalize_tempo(fit_grid(&found.beats)?);
    let (downbeat, sure) = find_downbeat(slice, RATE_ANALYSED, fit.beat, fit.offset);
    // shortcut: the analyser's confidence stands where Essentia's (over 3.5) did; the
    // mix limits are AutoMix's. Check MIN_GRID_CONFIDENCE against real pairs if mixes fall back.
    let confidence = found.confidence.clamp(0.0, 1.0)
        * (-(fit.residual_ms - TICK_JITTER_MS).max(0.0) / 50.0).exp()
        * (0.5 + 0.5 * sure);
    Some(LocalGrid {
        bpm: fit.bpm,
        beat_interval_sec: fit.beat,
        first_downbeat_sec: from + downbeat,
        grid_confidence: confidence,
    })
}

/// Beat This! over the opening and the end, replacing the analyser's grids wherever it
/// finds one, and the vocal curves the loop mix reads.
fn models(track: &mut Track, frames: &[Frame], mono: &[f32]) {
    let rate = f64::from(RATE);
    let duration = track.duration_sec;
    let window = |samples: &[f32], from: f64, to: f64, out: f64| {
        let a = ((from * rate).round() as usize).min(samples.len());
        let b = ((to * rate).round() as usize).min(samples.len());
        resample(&samples[a..b], rate, out)
    };
    let head = beats(
        &window(mono, 0.0, duration.min(BEAT_WINDOW_SEC), 22050.0),
        0.0,
    );
    let tail = if duration > BEAT_WINDOW_SEC {
        let from = duration - BEAT_WINDOW_SEC;
        beats(&window(mono, from, duration, 22050.0), from)
    } else {
        head.clone()
    };
    let side = |b: analysis::Beats| BeatSide {
        beats: b.beats,
        downbeats: b.downbeats,
        bpm: b.bpm,
        confidence: b.confidence,
    };
    track.head_beats = head.map(side);
    track.tail_beats = tail.map(side);
    if let Some(grid) = track.head_beats.as_ref().map(local_grid) {
        track.bpm = Some(grid.bpm);
        track.beat_interval_sec = Some(grid.beat_interval_sec);
        track.first_downbeat_sec = Some(grid.first_downbeat_sec);
        track.grid_confidence = grid.grid_confidence;
    }
    if let Some(side) = &track.tail_beats {
        track.tail_grid = Some(Some(local_grid(side)));
    }
    // The opening the incoming loop is looked for in, and the end the outgoing one is.
    let mut starts: Vec<f64> = [0.0, VOCAL_WINDOW_SEC]
        .into_iter()
        .filter(|s| s + VOCAL_WINDOW_SEC <= duration)
        .collect();
    starts.extend(
        (1..=3)
            .map(|k| duration - f64::from(k) * VOCAL_WINDOW_SEC)
            .filter(|s| *s >= 2.0 * VOCAL_WINDOW_SEC),
    );
    let channel = |side: usize| frames.iter().map(|f| f[side]).collect::<Vec<f32>>();
    let (left, right) = (channel(0), channel(1));
    let length = (VOCAL_WINDOW_SEC * 44100.0).floor() as usize;
    for start in starts {
        let cut = |samples: &[f32]| {
            let mut out = window(samples, start, start + VOCAL_WINDOW_SEC, 44100.0);
            out.truncate(length);
            out
        };
        if let Some(curve) = vocal_curve(&cut(&left), &cut(&right)) {
            track.vocals.push(VocalWindow {
                start_sec: start,
                fps: VOCAL_FPS,
                curve,
            });
        }
    }
}

/// A model's grid as AutoMix's constant grid: the phone's confidence (0.35 to 0.95,
/// beatmatch from 0.55) mapped onto AutoMix's, so 0.55 lands at 0.33 and 0.95 at 1.
fn local_grid(side: &BeatSide) -> LocalGrid {
    let beat = fit_grid(&side.beats).map_or(60.0 / side.bpm, |fit| normalize_tempo(fit).beat);
    LocalGrid {
        bpm: 60.0 / beat,
        beat_interval_sec: beat,
        first_downbeat_sec: side
            .downbeats
            .first()
            .or(side.beats.first())
            .copied()
            .unwrap_or(0.0),
        grid_confidence: ((side.confidence - 0.35) / 0.6).clamp(0.0, 1.0),
    }
}

/// Loudness per window, the loudest 1.
pub fn energy_curve(samples: &[f32], rate: f64, window: f64) -> Vec<f64> {
    let size = ((window * rate).round() as usize).max(1);
    let curve: Vec<f64> = samples
        .chunks(size)
        .map(|chunk| {
            (chunk.iter().map(|s| f64::from(s * s)).sum::<f64>() / chunk.len() as f64).sqrt()
        })
        .collect();
    let peak = curve.iter().copied().fold(1e-9, f64::max);
    curve.into_iter().map(|v| v / peak).collect()
}

/// The quiet start and end: before and after two windows in a row at 60% of the peak.
pub fn intro_outro(curve: &[f64], window: f64, duration: f64) -> (f64, f64) {
    let full = |i: usize| curve[i] >= 0.6 && curve[i + 1] >= 0.6;
    let pairs = curve.len().saturating_sub(1);
    let intro = (0..pairs)
        .find(|i| full(*i))
        .map_or(0.0, |i| i as f64 * window);
    let outro = (0..pairs)
        .rev()
        .find(|i| full(*i))
        .map_or(duration, |i| duration.min((i + 2) as f64 * window));
    (intro.min(duration / 3.0), outro.max(duration / 2.0))
}

/// "A♭ minor" on the Camelot wheel: 1A.
pub fn camelot_of(key: &str) -> Option<Camelot> {
    let (root, scale) = key.split_once(' ')?;
    let root = root.replace('♯', "#").replace('♭', "b");
    const SHARPS: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    const FLATS: [&str; 12] = [
        "C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B",
    ];
    let pitch = SHARPS
        .iter()
        .position(|n| *n == root)
        .or_else(|| FLATS.iter().position(|n| *n == root))?;
    // C major is 8B and A minor 8A; each fifth up is one more on the wheel.
    let (letter, from) = match scale {
        "major" => ('B', 0),
        "minor" => ('A', 9),
        _ => return None,
    };
    let fifths = ((pitch + 12 - from) * 7) % 12;
    Some(Camelot {
        num: ((fifths + 7) % 12 + 1) as u8,
        letter,
    })
}

/// How well two keys go together: the same 3, a step around or across the wheel 2.5,
/// two steps 1, otherwise 0.
pub fn camelot_score(from: Camelot, to: Camelot) -> f64 {
    let distance = |a: u8, b: u8| ((a + 12 - b) % 12).min((b + 12 - a) % 12);
    let d = distance(from.num, to.num);
    match (from.letter == to.letter, d) {
        (true, 0) => 3.0,
        (true, 1) | (false, 0) => 2.5,
        (true, 2) => 1.0,
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_land_on_the_wheel() {
        let wheel = |key: &str| camelot_of(key).map(|c| format!("{}{}", c.num, c.letter));
        let expected = [
            ("C major", "8B"),
            ("G major", "9B"),
            ("B major", "1B"),
            ("F♯ major", "2B"),
            ("B♭ major", "6B"),
            ("F major", "7B"),
            ("A minor", "8A"),
            ("E minor", "9A"),
            ("A♭ minor", "1A"),
            ("C minor", "5A"),
            ("D minor", "7A"),
            ("C♯ minor", "12A"),
            ("E♭ major", "5B"),
        ];
        for (key, place) in expected {
            assert_eq!(wheel(key).as_deref(), Some(place), "{key}");
        }
        assert_eq!(
            camelot_score(
                camelot_of("A minor").unwrap(),
                camelot_of("C major").unwrap()
            ),
            2.5
        );
    }

    #[test]
    fn the_quiet_ends_are_the_intro_and_outro() {
        let curve = [0.1, 0.2, 0.7, 0.9, 1.0, 0.8, 0.3, 0.1];
        assert_eq!(intro_outro(&curve, 10.0, 80.0), (20.0, 60.0));
    }
}
