//! Karaoke: the lead vocal turned down by open-unmix's mask, each bin keeping
//! `1 - (1 - level) * mask` of itself. Ciel Desktop's `playback/karaoke/dsp.ts` and
//! `masks.ts` (VocalCut.kt and TrackMasks.kt on the phone).
//!
//! Periodic Hann of `FFT` samples every `HOP`, the model's own front end, so a mask frame
//! lines up with its sound. Out comes the input `LATENCY` frames later; where the last
//! four frames were left alone, that delayed input itself, so a level of 1 is the song
//! exactly.

use std::{
    collections::BTreeMap,
    f64::consts::PI,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
};

use crate::{
    Frame, RATE,
    analysis::spectra::{Complex, fft},
};

const FFT: usize = 4096;
const HOP: usize = 1024;
const BINS: usize = FFT / 2 + 1;
pub const LATENCY: usize = FFT;
/// Four Hann² a quarter frame apart.
const OVERLAP: f64 = 1.5;
const GLIDE: f32 = 0.5;
const SETTLED: f32 = 0.01;

/// The model's windows: window `k` covers `STEP_SEC * k` for about 22.3 s, so each overlaps
/// the next; a frame reads the earlier one until `EDGE_SEC` into the overlap, a window's
/// padded edges being its least trustworthy part.
pub const STEP_SEC: f64 = 20.0;
const EDGE_SEC: f64 = 1.0;
pub const MODEL_RATE: f64 = 44100.0;
const MODEL_FPS: f64 = MODEL_RATE / HOP as f64;
/// Samples in one model window at `MODEL_RATE`.
pub const WINDOW_SAMPLES: usize = 959 * HOP;

/// One window's mask: a byte a cell, `[channel][bin][frame]`, frame 0 at `start` seconds.
pub struct Window {
    pub start: f64,
    pub values: Vec<u8>,
    pub frames: usize,
}

/// The window under `seconds` and the one after it.
pub fn needed_windows(seconds: f64) -> (usize, usize) {
    let mut first = (seconds.max(0.0) / STEP_SEC).floor() as usize;
    if first > 0 && seconds - first as f64 * STEP_SEC < EDGE_SEC {
        first -= 1;
    }
    (first, first + 1)
}

/// The playing song's masks, as far as they are worked out.
#[derive(Default)]
pub struct Masks {
    pub id: String,
    windows: BTreeMap<usize, Arc<Window>>,
}

impl Masks {
    /// Starts on another song's masks.
    pub fn follow(&mut self, id: &str) {
        if self.id != id {
            self.id = id.to_owned();
            self.windows.clear();
        }
    }

    pub fn add(&mut self, index: usize, window: Arc<Window>) {
        self.windows.insert(index, window);
    }

    pub fn has(&self, index: usize) -> bool {
        self.windows.contains_key(&index)
    }

    /// Lets go of the windows wholly behind `seconds`.
    pub fn drop_before(&mut self, seconds: f64) {
        let (first, _) = needed_windows(seconds);
        self.windows.retain(|index, _| *index >= first);
    }

    fn window_for(&self, seconds: f64) -> Option<&Window> {
        let k = (seconds / STEP_SEC).floor() as usize;
        let covers = |index: usize, margin: f64| {
            let window = self.windows.get(&index)?;
            let end = window.start + window.frames as f64 / MODEL_FPS - margin;
            (seconds >= window.start && seconds < end).then_some(&**window)
        };
        let own = covers(k, 0.0);
        let earlier = k.checked_sub(1).and_then(|k| covers(k, EDGE_SEC));
        match (own, earlier) {
            (Some(own), Some(_)) if seconds - own.start >= EDGE_SEC => Some(own),
            (own, earlier) => earlier.or(own),
        }
    }

    /// Fills `into` for one channel of the frame centred on track frame `at`.
    fn mask_at(&self, at: u64, channel: usize, into: &mut [f32]) -> bool {
        let seconds = at as f64 / f64::from(RATE);
        let Some(window) = self.window_for(seconds) else {
            return false;
        };
        let frame = ((seconds - window.start) * MODEL_FPS).round();
        if frame < 0.0 || frame as usize >= window.frames {
            return false;
        }
        let (frame, scale) = (frame as usize, f64::from(RATE) / MODEL_RATE);
        for (bin, value) in into.iter_mut().enumerate() {
            let b = (BINS - 1).min((bin as f64 * scale + 0.5).floor() as usize);
            *value = f32::from(window.values[(channel * BINS + b) * window.frames + frame]) / 255.0;
        }
        true
    }
}

/// What the player and the sound share while Karaoke is on.
#[derive(Clone)]
pub struct Singing {
    pub masks: Arc<Mutex<Masks>>,
    /// The level as `f32` bits: 1 leaves the vocal alone, 0 takes all the mask finds.
    pub level: Arc<AtomicU32>,
}

impl Singing {
    pub fn new(level: f32) -> Self {
        Self {
            masks: Arc::default(),
            level: Arc::new(AtomicU32::new(level.to_bits())),
        }
    }

    pub fn set_level(&self, level: f32) {
        self.level.store(level.clamp(0.0, 1.0).to_bits(), Relaxed);
    }
}

/// The cut, in the mixer.
pub(crate) struct VocalCut {
    singing: Singing,
    applied: f32,
    /// Input frames taken in, and where in the song the latest one was from.
    fed: u64,
    offset: i64,
    filled: usize,
    cut_frames: usize,
    history: [Vec<f32>; 2],
    sum: [Vec<f64>; 2],
    ready: [Vec<f32>; 2],
    spectrum: Vec<Complex>,
    mask: Vec<f32>,
    window: Vec<f64>,
}

impl VocalCut {
    pub fn new(singing: Singing) -> Self {
        Self {
            applied: f32::from_bits(singing.level.load(Relaxed)),
            singing,
            fed: 0,
            offset: 0,
            filled: 0,
            cut_frames: 0,
            history: [vec![0.0; FFT], vec![0.0; FFT]],
            sum: [vec![0.0; FFT], vec![0.0; FFT]],
            ready: [vec![0.0; HOP], vec![0.0; HOP]],
            spectrum: vec![Complex::default(); FFT],
            mask: vec![0.0; BINS],
            window: (0..FFT)
                .map(|i| 0.5 - 0.5 * (2.0 * PI * i as f64 / FFT as f64).cos())
                .collect(),
        }
    }

    /// One frame in, the one `LATENCY` frames back out. `at` is where `input` is in the
    /// song, when that's known.
    pub fn run(&mut self, input: Frame, at: Option<u64>) -> Frame {
        if let Some(at) = at {
            self.offset = at as i64 - self.fed as i64;
        }
        let out = [self.ready[0][self.filled], self.ready[1][self.filled]];
        for (c, sample) in input.into_iter().enumerate() {
            self.history[c][FFT - HOP + self.filled] = sample;
        }
        self.fed += 1;
        self.filled += 1;
        if self.filled == HOP {
            self.filled = 0;
            self.frame();
        }
        out
    }

    fn frame(&mut self) {
        let level = f32::from_bits(self.singing.level.load(Relaxed));
        let step = level - self.applied;
        self.applied = if step.abs() < SETTLED {
            level
        } else {
            self.applied + step * GLIDE
        };
        // the frame just filled is centred half a frame back
        let centre = self.fed as i64 - (FFT / 2) as i64 + self.offset;
        let mut cut = false;
        for c in 0..2 {
            let masked = self.applied < 1.0
                && centre >= 0
                && self
                    .singing
                    .masks
                    .try_lock()
                    .is_ok_and(|masks| masks.mask_at(centre as u64, c, &mut self.mask));
            let (x, acc, w) = (&self.history[c], &mut self.sum[c], &self.window);
            if masked {
                cut = true;
                for t in 0..FFT {
                    self.spectrum[t] = Complex {
                        re: f64::from(x[t]) * w[t],
                        im: 0.0,
                    };
                }
                fft(&mut self.spectrum);
                for k in 0..BINS {
                    let keep = f64::from(1.0 - (1.0 - self.applied) * self.mask[k]);
                    self.spectrum[k] = Complex {
                        re: self.spectrum[k].re * keep,
                        im: self.spectrum[k].im * keep,
                    };
                }
                // the inverse, as the forward transform of the conjugate
                for k in 1..FFT / 2 {
                    let mirrored = self.spectrum[k];
                    self.spectrum[FFT - k] = Complex {
                        re: mirrored.re,
                        im: -mirrored.im,
                    };
                }
                for value in &mut self.spectrum {
                    value.im = -value.im;
                }
                fft(&mut self.spectrum);
                for t in 0..FFT {
                    acc[t] += self.spectrum[t].re / FFT as f64 * w[t] / OVERLAP;
                }
            } else {
                for t in 0..FFT {
                    acc[t] += f64::from(x[t]) * w[t] * w[t] / OVERLAP;
                }
            }
        }
        if cut {
            self.cut_frames = FFT / HOP;
        }
        for c in 0..2 {
            // the block leaving now is covered by this frame and the three before it
            for t in 0..HOP {
                self.ready[c][t] = if self.cut_frames > 0 {
                    self.sum[c][t] as f32
                } else {
                    self.history[c][t]
                };
            }
            self.sum[c].copy_within(HOP.., 0);
            self.sum[c][FFT - HOP..].fill(0.0);
            self.history[c].copy_within(HOP.., 0);
        }
        self.cut_frames = self.cut_frames.saturating_sub(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(frames: usize) -> Vec<Frame> {
        (0..frames)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                [
                    (t * 440.0 * std::f32::consts::TAU).sin() * 0.5,
                    (t * 660.0 * std::f32::consts::TAU).sin() * 0.5,
                ]
            })
            .collect()
    }

    fn run(level: f32, mask: u8) -> (Vec<Frame>, Vec<Frame>) {
        let singing = Singing::new(level);
        let frames = 2 * (WINDOW_SAMPLES as f64 * f64::from(RATE) / MODEL_RATE) as usize / 3;
        let model_frames = 960;
        let window = Window {
            start: 0.0,
            values: vec![mask; 2 * BINS * model_frames],
            frames: model_frames,
        };
        singing.masks.lock().unwrap().add(0, Arc::new(window));
        let mut cut = VocalCut::new(singing);
        let input = song(frames);
        let out = input
            .iter()
            .enumerate()
            .map(|(i, f)| cut.run(*f, Some(i as u64)))
            .collect();
        (input, out)
    }

    #[test]
    fn a_level_of_one_is_the_song_delayed() {
        let (input, out) = run(1.0, 255);
        assert!(out[LATENCY..].iter().zip(&input).all(|(a, b)| a == b));
    }

    #[test]
    fn an_empty_mask_gives_the_song_back_and_a_full_one_takes_it_away() {
        let (input, out) = run(0.0, 0);
        let worst = out[2 * LATENCY..]
            .iter()
            .zip(&input[LATENCY..])
            .map(|(a, b)| (a[0] - b[0]).abs().max((a[1] - b[1]).abs()))
            .fold(0.0, f32::max);
        assert!(worst < 1e-4, "{worst}");
        let (_, out) = run(0.0, 255);
        let loudest = out[2 * LATENCY..]
            .iter()
            .map(|f| f[0].abs().max(f[1].abs()))
            .fold(0.0, f32::max);
        assert!(loudest < 1e-4, "{loudest}");
    }

    #[test]
    fn windows_hand_over_after_the_edge() {
        assert_eq!(needed_windows(5.0), (0, 1));
        assert_eq!(needed_windows(20.5), (0, 1));
        assert_eq!(needed_windows(21.5), (1, 2));
    }

    /// What 2.x and the phone are tested against.
    #[test]
    fn cuts_the_recorded_sample_as_today() {
        let file = include_str!("../tests/fixtures/karaoke-vectors.json");
        let sample: serde_json::Value = serde_json::from_str(file).unwrap();
        let singing = Singing::new(1.0);
        // Eight tenths of the lows are voice, and a tenth of the rest.
        let side = (0..BINS).flat_map(|k| [if k < 70 { 204 } else { 26 }; 64]);
        let window = Window {
            start: 0.0,
            values: side.clone().chain(side).collect(),
            frames: 64,
        };
        singing.masks.lock().unwrap().add(0, Arc::new(window));
        let mut cut = VocalCut::new(singing.clone());
        // Down from all of it, as the recording was.
        singing.set_level(sample["level"].as_f64().unwrap() as f32);
        let tone = |hz: f64, t: u64, by: f64| (2.0 * PI * hz * t as f64 / MODEL_RATE + by).sin();
        let heard: Vec<f32> = (0..sample["frames"].as_u64().unwrap())
            .flat_map(|t| {
                let side = |c: f64| (0.5 * tone(220.0, t, 0.0) + 0.3 * tone(3000.0, t, c)) as f32;
                cut.run([side(0.0), side(1.0)], Some(t))
            })
            .collect();
        let places = sample["indices"].as_array().unwrap().iter();
        let values = sample["values"].as_array().unwrap();
        for (place, value) in places.zip(values) {
            let place = place.as_u64().unwrap() as usize;
            // The first block has sound from before the song, which is never cut here.
            if place >= 2 * (LATENCY + HOP) {
                let gap = f64::from(heard[place]) - value.as_f64().unwrap();
                // A byte holds the mask, so it is a little coarser than the recording's.
                assert!(gap.abs() < 1e-3, "{place}: {gap}");
            }
        }
    }
}
