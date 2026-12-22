//! Playing sound faster or slower with its pitch kept: Signalsmith Stretch
//! (third_party/signalsmith, MIT), the stretcher Ciel Android and Desktop use too.
#![allow(unsafe_code)]

use std::ffi::c_void;

use crate::{Frame, RATE, lab::Settings};

unsafe extern "C" {
    fn signalsmith_stretch_create_preset_default(channels: i32, rate: f32) -> *mut c_void;
    fn signalsmith_stretch_destroy(handle: *mut c_void);
    fn signalsmith_stretch_reset(handle: *mut c_void);
    fn signalsmith_stretch_set_transpose_factor_semitones(
        handle: *mut c_void,
        semitones: f32,
        tonality_limit: f32,
    );
    fn signalsmith_stretch_input_latency(handle: *mut c_void) -> usize;
    fn signalsmith_stretch_output_latency(handle: *mut c_void) -> usize;
    fn signalsmith_stretch_seek(handle: *mut c_void, input: *mut f32, length: usize, rate: f64);
    fn signalsmith_stretch_process(
        handle: *mut c_void,
        input: *mut f32,
        input_length: usize,
        output: *mut f32,
        output_length: usize,
    );
}

/// One stereo stretcher at Ciel's rate.
pub struct Stretch {
    handle: *mut c_void,
}

// SAFETY: the stretcher is plain memory, used by one thread at a time (`&mut self`).
unsafe impl Send for Stretch {}

impl Default for Stretch {
    fn default() -> Self {
        // SAFETY: creates an instance this value owns and destroys on drop.
        let handle = unsafe { signalsmith_stretch_create_preset_default(2, RATE as f32) };
        assert!(!handle.is_null(), "no memory for the stretcher");
        Self { handle }
    }
}

impl Drop for Stretch {
    fn drop(&mut self) {
        // SAFETY: created in `default`, destroyed once.
        unsafe { signalsmith_stretch_destroy(self.handle) }
    }
}

impl Stretch {
    pub fn reset(&mut self) {
        // SAFETY: a live handle.
        unsafe { signalsmith_stretch_reset(self.handle) }
    }

    /// How far behind its input the output is: input frames to feed ahead, and output
    /// frames it lags. Together, the frames to play ahead to land on time.
    pub fn latency(&self) -> (usize, usize) {
        // SAFETY: a live handle.
        unsafe {
            (
                signalsmith_stretch_input_latency(self.handle),
                signalsmith_stretch_output_latency(self.handle),
            )
        }
    }

    /// Primes it with the sound just before where playing starts, so it starts cleanly.
    pub fn seek(&mut self, before: &[Frame], rate: f64) {
        let mut input = before.to_vec();
        // SAFETY: `input` is `len` interleaved stereo frames; the stretcher only reads it.
        unsafe {
            signalsmith_stretch_seek(self.handle, input.as_mut_ptr().cast(), input.len(), rate)
        }
    }

    pub fn transpose(&mut self, semitones: f32) {
        // SAFETY: a live handle. No tonality limit.
        unsafe { signalsmith_stretch_set_transpose_factor_semitones(self.handle, semitones, 0.0) }
    }

    /// Stretches `input` into `output`: the rate is their lengths' ratio.
    pub fn process(&mut self, input: &[Frame], output: &mut [Frame]) {
        let mut input = input.to_vec();
        // SAFETY: both are interleaved stereo frames of the lengths given; it only reads `input`.
        unsafe {
            signalsmith_stretch_process(
                self.handle,
                input.as_mut_ptr().cast(),
                input.len(),
                output.as_mut_ptr().cast(),
                output.len(),
            );
        }
    }
}

/// Speed and pitch over everything that plays.
// shortcut: the position runs ahead of the speakers by the stretcher's lag, about 0.1 s.
#[derive(Default)]
pub(crate) struct Tune {
    stretch: Stretch,
    speed: f64,
    /// Input owed from rounding, under one frame.
    owed: f64,
    input: Vec<Frame>,
}

impl Tune {
    /// Makes `tune` what `settings` ask for. With neither, there is none, and the sound goes
    /// through untouched.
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
        // Crossings of zero upwards over the settled half count the pitch.
        let half = &out[out.len() / 2..];
        let ups = half
            .windows(2)
            .filter(|w| w[0][0] < 0.0 && w[1][0] >= 0.0)
            .count();
        let heard = ups as f64 / (half.len() as f64 / rate);
        assert!((heard - 440.0).abs() < 8.0, "{heard} Hz");
    }
}
