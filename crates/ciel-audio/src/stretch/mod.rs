//! Plays sound faster or slower without changing its pitch. A Rust port of Signalsmith
//! Stretch 1.3 (MIT, Geraint Luff / Signalsmith Audio; see LICENSE-SIGNALSMITH), the same
//! library the Android and desktop apps use, with its default settings.

mod stft;
mod vocoder;

use rustfft::num_complex::Complex32;

use crate::{Frame, RATE, lab::Settings};
use stft::Stft;
use vocoder::{Block, Vocoder};

/// Input quieter than this in total counts as silence.
const SILENCE: f32 = 1e-15;

/// One stereo stretcher at Ciel's rate.
pub struct Stretch {
    stft: Stft,
    vocoder: Vocoder,
    spectra: [Vec<Complex32>; 2],
    pitch: f32,
    /// Output frames since the last block. The next is due at the interval.
    since: usize,
    /// Where the last block's input ended, from the start of what's being processed.
    heard: i64,
    /// The stretch a seek asks of the next block.
    sought: Option<f32>,
    silent: usize,
    first_silence: bool,
}

impl Default for Stretch {
    fn default() -> Self {
        let rate = f64::from(RATE);
        let stft = Stft::new((rate * 0.12) as usize, (rate * 0.03) as usize);
        let bins = stft.bins();
        Self {
            vocoder: Vocoder::new(bins),
            spectra: [vec![Complex32::ZERO; bins], vec![Complex32::ZERO; bins]],
            stft,
            pitch: 1.0,
            since: usize::MAX,
            heard: -1,
            sought: None,
            silent: 0,
            first_silence: true,
        }
    }
}

impl Stretch {
    pub fn reset(&mut self) {
        self.stft.reset();
        self.vocoder.clear();
        self.since = usize::MAX;
        self.heard = -1;
        self.sought = None;
        self.silent = 0;
    }

    /// How far output lags input: input frames to feed early, and output frames of delay.
    pub fn latency(&self) -> (usize, usize) {
        let middle = self.stft.middle();
        (self.stft.block - middle, middle)
    }

    /// Feeds it the sound just before the start point, so playback starts cleanly.
    pub fn seek(&mut self, before: &[Frame], rate: f64) {
        let held = self.stft.block + self.stft.interval;
        let kept = &before[before.len().saturating_sub(held)..];
        // If that is less than a block, pad it with silence first.
        self.stft.push(&vec![[0.0; 2]; held - kept.len()]);
        self.stft.push(kept);
        if energy(kept) >= SILENCE {
            self.silent = 0;
            self.first_silence = true;
        }
        let interval = self.stft.interval as f64;
        self.sought = Some(match rate * interval > 1.0 {
            true => (1.0 / rate) as f32,
            false => interval as f32,
        });
    }

    pub fn transpose(&mut self, semitones: f32) {
        self.pitch = 2f64.powf(f64::from(semitones / 12.0)) as f32;
    }

    /// Stretches `input` into `output`. The speed is the ratio of their lengths.
    pub fn process(&mut self, input: &[Frame], output: &mut [Frame]) {
        let mut copied = 0;
        if energy(input) < SILENCE {
            if self.silent >= 2 * self.stft.block {
                if self.first_silence {
                    self.first_silence = false;
                    self.since = usize::MAX;
                    self.vocoder.clear();
                }
                // Nothing to stretch: copy it straight through.
                for (i, frame) in output.iter_mut().enumerate() {
                    *frame = match input.len() {
                        0 => [0.0; 2],
                        all => input[i % all],
                    };
                }
                self.copy(input, &mut copied, input.len());
                return;
            }
            self.silent += input.len();
        } else {
            self.silent = 0;
            self.first_silence = true;
        }

        let all = output.len();
        for (at, frame) in output.iter_mut().enumerate() {
            if self.since >= self.stft.interval {
                self.since = 0;
                let end = (at as f32 * input.len() as f32 / all as f32).round() as usize;
                let step = end as i64 - self.heard;
                self.heard = end as i64;
                self.copy(input, &mut copied, end);
                self.block(step);
            }
            self.since += 1;
            *frame = self.stft.pop();
        }
        self.copy(input, &mut copied, input.len());
        self.heard -= input.len() as i64;
    }

    /// Takes in input up to `end`, keeping only as much of the latest as fits.
    fn copy(&mut self, input: &[Frame], copied: &mut usize, end: usize) {
        let length = (self.stft.block + self.stft.interval).min(end - *copied);
        self.stft.push(&input[end - length..end]);
        *copied = end;
    }

    /// Processes one block: predicts its stretched spectrum and adds it to the output.
    /// `step` is how much input has passed since the last block.
    fn block(&mut self, step: i64) {
        let sought = self.sought.take();
        let interval = self.stft.interval;
        let new = sought.is_some() || step > 0;
        let stretch = sought.unwrap_or_else(|| interval as f32 / (step as f32).max(1.0));
        if new {
            // The previous block must be one interval back, give or take a frame.
            if sought.is_some() || (step - interval as i64).abs() > 1 {
                self.hear(interval);
                self.vocoder.take_previous(&self.spectra);
            }
            self.hear(0);
            self.vocoder.take_input(&self.spectra);
        }
        self.vocoder.run(&Block {
            new,
            stretch,
            pitch: self.pitch,
            size: self.stft.size,
            interval,
        });
        self.vocoder.give_output(&mut self.spectra);
        self.stft.synthesise(&self.spectra);
    }

    fn hear(&mut self, past: usize) {
        for (channel, spectrum) in self.spectra.iter_mut().enumerate() {
            self.stft.analyse(channel, past, spectrum);
        }
    }
}

fn energy(frames: &[Frame]) -> f32 {
    frames.iter().flatten().map(|s| s * s).sum()
}

/// Speed and pitch for everything that plays.
// shortcut: the reported position is ahead of the speakers by the stretcher's delay,
// about 0.1 s.
#[derive(Default)]
pub(crate) struct Tune {
    stretch: Stretch,
    speed: f64,
    /// Input still owed because of rounding, less than one frame.
    owed: f64,
    input: Vec<Frame>,
}

impl Tune {
    /// Sets `tune` up as `settings` ask. With no speed or pitch change there is no
    /// stretcher and sound passes through.
    pub fn set(tune: &mut Option<Box<Self>>, settings: &Settings) {
        let settings = settings.clone().normalized();
        let follows = match settings.keep_pitch {
            true => 0.0,
            false => 12.0 * settings.speed.log2(),
        };
        let semitones = settings.pitch + follows;
        if settings.speed == 1.0 && semitones == 0.0 {
            *tune = None;
            return;
        }
        let tune = tune.get_or_insert_default();
        tune.speed = settings.speed.into();
        tune.stretch.transpose(semitones);
    }

    /// Fills `out`, taking as much from `next` as the speed needs.
    pub fn fill(&mut self, out: &mut [Frame], mut next: impl FnMut() -> Frame) {
        self.owed += out.len() as f64 * self.speed;
        let wanted = self.owed as usize;
        self.owed -= wanted as f64;
        self.input.clear();
        self.input.extend((0..wanted).map(|_| next()));
        self.stretch.process(&self.input, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_keeps_its_pitch_at_another_speed() {
        let rate = f64::from(RATE);
        let tone: Vec<Frame> = (0..RATE as usize * 2)
            .map(|i| [(i as f64 * 440.0 * std::f64::consts::TAU / rate).sin() as f32 * 0.5; 2])
            .collect();
        let mut stretch = Stretch::default();
        // 1.25 times as fast: 2 s of sound in 1.6 s.
        let mut out = vec![[0.0; 2]; (tone.len() as f64 / 1.25) as usize];
        stretch.process(&tone, &mut out);
        // Counting upward zero crossings over the steady half gives the pitch.
        let half = &out[out.len() / 2..];
        let ups = half
            .windows(2)
            .filter(|w| w[0][0] < 0.0 && w[1][0] >= 0.0)
            .count();
        let heard = ups as f64 / (half.len() as f64 / rate);
        assert!((heard - 440.0).abs() < 8.0, "{heard} Hz");
    }
}
