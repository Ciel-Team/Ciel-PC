//! The stretcher's frequency transform: overlapping blocks in, and the same added back
//! together out.

use std::{f64::consts::PI, sync::Arc};

use rustfft::{Fft, FftPlanner, num_complex::Complex32};

use crate::Frame;

const ALMOST_ZERO: f32 = 1e-30;
/// How much the windows are assumed to have added up before the first block.
const START_WEIGHT: f32 = 0.1;

pub(crate) struct Stft {
    /// Frames in a block, and between blocks.
    pub block: usize,
    pub interval: usize,
    /// Points in the transform, half of which are bins.
    pub size: usize,
    window: Vec<f32>,
    input: Vec<Frame>,
    input_at: usize,
    output: Vec<Frame>,
    /// The window total at each output frame, to divide by.
    products: Vec<f32>,
    output_at: usize,
    forward: Arc<dyn Fft<f32>>,
    inverse: Arc<dyn Fft<f32>>,
    half_turn: Vec<Complex32>,
    buffer: Vec<Complex32>,
    scratch: Vec<Complex32>,
}

impl Stft {
    pub fn new(block: usize, interval: usize) -> Self {
        let size = 4 * fast_size_above(block.div_ceil(2).div_ceil(2));
        let mut planner = FftPlanner::new();
        let (forward, inverse) = (
            planner.plan_fft_forward(size),
            planner.plan_fft_inverse(size),
        );
        let scratch = forward
            .get_inplace_scratch_len()
            .max(inverse.get_inplace_scratch_len());
        let half_turn = (0..size)
            .map(|n| {
                let angle = -PI * n as f64 / size as f64;
                Complex32::new(angle.cos() as f32, angle.sin() as f32)
            })
            .collect();
        let mut stft = Self {
            block,
            interval,
            size,
            window: window(block, interval),
            input: vec![[0.0; 2]; block + interval + 1],
            input_at: 0,
            output: vec![[0.0; 2]; block],
            products: vec![0.0; block],
            output_at: 0,
            forward,
            inverse,
            half_turn,
            buffer: vec![Complex32::ZERO; size],
            scratch: vec![Complex32::ZERO; scratch],
        };
        stft.reset();
        stft
    }

    pub fn bins(&self) -> usize {
        self.size / 2
    }

    /// Where a block is centred: how far input is ahead, and output behind.
    pub fn middle(&self) -> usize {
        self.block / 2
    }

    pub fn reset(&mut self) {
        self.input_at = self.block;
        self.output_at = 0;
        self.input.fill([0.0; 2]);
        self.output.fill([0.0; 2]);
        self.products.fill(0.0);
        self.add_window_product();
        for i in (0..self.block - self.interval).rev() {
            self.products[i] += self.products[i + self.interval];
        }
        for product in &mut self.products {
            *product = *product * START_WEIGHT + ALMOST_ZERO;
        }
        // Ready for the first block immediately.
        for _ in 0..self.interval {
            self.pop();
        }
    }

    pub fn push(&mut self, frames: &[Frame]) {
        for &frame in frames {
            self.input[self.input_at] = frame;
            self.input_at = (self.input_at + 1) % self.input.len();
        }
    }

    /// The next output frame.
    pub fn pop(&mut self) -> Frame {
        let at = self.output_at;
        let frame = self.output[at].map(|sample| sample / self.products[at]);
        self.output[at] = [0.0; 2];
        self.products[at] = ALMOST_ZERO;
        self.output_at = (at + 1) % self.block;
        frame
    }

    /// One channel's spectrum for the block that ended `past` frames ago.
    pub fn analyse(&mut self, channel: usize, past: usize, spectrum: &mut [Complex32]) {
        let held = self.input.len();
        let start = (2 * held + self.input_at - self.block - past) % held;
        let middle = self.middle();
        self.buffer.fill(Complex32::ZERO);
        for i in 0..self.block {
            let sample = self.input[(start + i) % held][channel] * self.window[i];
            // Flips the sign where the window wraps, to match the half-bin shift.
            match i < middle {
                true => self.buffer[self.size - middle + i].re = -sample,
                false => self.buffer[i - middle].re = sample,
            }
        }
        for (value, turn) in self.buffer.iter_mut().zip(&self.half_turn) {
            *value = turn * value.re;
        }
        self.forward
            .process_with_scratch(&mut self.buffer, &mut self.scratch);
        spectrum.copy_from_slice(&self.buffer[..self.size / 2]);
    }

    /// Adds a block of these spectra onto the output.
    pub fn synthesise(&mut self, spectra: &[Vec<Complex32>; 2]) {
        self.add_window_product();
        let middle = self.middle();
        for (channel, spectrum) in spectra.iter().enumerate() {
            for (k, &bin) in spectrum.iter().enumerate() {
                self.buffer[k] = bin;
                self.buffer[self.size - 1 - k] = bin.conj();
            }
            self.inverse
                .process_with_scratch(&mut self.buffer, &mut self.scratch);
            for i in 0..self.block {
                let (n, sign) = match i < middle {
                    true => (self.size - middle + i, -1.0),
                    false => (i - middle, 1.0),
                };
                let value = (self.buffer[n] * self.half_turn[n].conj()).re;
                let at = (self.output_at + i) % self.block;
                self.output[at][channel] += value * (sign * self.window[i]);
            }
        }
    }

    fn add_window_product(&mut self) {
        for (i, window) in self.window.iter().enumerate() {
            let at = (self.output_at + i) % self.block;
            self.products[at] += window * window * self.size as f32;
        }
    }
}

/// A length whose only factors are 2, 3 and 5.
fn fast_size_above(size: usize) -> usize {
    let mut power = 1;
    while (power < 16 && power < size) || power * 8 < size {
        power *= 2;
    }
    let multiple = size.div_ceil(power);
    power * if multiple == 7 { 8 } else { multiple }
}

/// The Bessel function I0, summed as far as Signalsmith does.
fn bessel0(x: f64) -> f64 {
    let (mut sum, mut term, mut m) = (0.0, 1.0, 0.0);
    while term > 1e-4 {
        sum += term;
        m += 1.0;
        term *= (x * x) / (4.0 * m * m);
    }
    sum
}

/// A Kaiser window scaled so that its squares, one interval apart, add up to one.
fn window(block: usize, interval: usize) -> Vec<f32> {
    let width = block as f64 / interval as f64;
    let width = width + 8.0 / ((width + 3.0) * (width + 3.0)) + 0.25 * (3.0 - width).max(0.0);
    let width = width.max(2.0);
    let beta = (width * width * 0.25 - 1.0).sqrt() * PI;
    let scale = 1.0 / bessel0(beta);
    let step = 1.0 / block as f64;
    let mut window: Vec<f32> = (0..block)
        .map(|i| {
            let r = (2 * i + 1) as f64 * step - 1.0;
            (bessel0(beta * (1.0 - r * r).sqrt()) * scale) as f32
        })
        .collect();
    for first in 0..interval {
        let places = (first..block).step_by(interval);
        let squares: f64 = places
            .clone()
            .map(|i| f64::from(window[i] * window[i]))
            .sum();
        let factor = 1.0 / squares.sqrt();
        for i in places {
            window[i] = (f64::from(window[i]) * factor) as f32;
        }
    }
    window
}
