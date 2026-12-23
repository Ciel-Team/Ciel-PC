//! The phase vocoder: works out the phases of the stretched sound from the current and
//! previous spectrum. Peaks move together when pitch changes, and the louder channel
//! decides for both.

use std::f32::consts::TAU;

use rustfft::num_complex::Complex32;

const NOISE_FLOOR: f32 = 1e-15;
/// Beyond this stretch, phases are randomised to avoid ringing.
const CLEAN_STRETCH: f32 = 2.0;

#[derive(Clone, Copy, Default)]
struct Band {
    input: Complex32,
    previous: Complex32,
    output: Complex32,
    energy: f32,
}

#[derive(Clone, Copy, Default)]
struct Prediction {
    energy: f32,
    input: Complex32,
}

impl Prediction {
    /// The direction of `phase` with the predicted energy.
    fn output(self, phase: Complex32) -> Complex32 {
        let (mut phase, mut norm) = (phase, phase.norm_sqr());
        if norm <= NOISE_FLOOR {
            phase = self.input;
            norm = self.input.norm_sqr() + NOISE_FLOOR;
        }
        phase * (self.energy / norm).sqrt()
    }
}

struct Peak {
    input: f32,
    output: f32,
}

pub(crate) struct Vocoder {
    bands: [Vec<Band>; 2],
    predictions: [Vec<Prediction>; 2],
    energy: Vec<f32>,
    smoothed: Vec<f32>,
    /// For each output bin, the input bin it comes from and how much that is stretched.
    map: Vec<(f32, f32)>,
    peaks: Vec<Peak>,
}

/// What one block needs done.
pub(crate) struct Block {
    /// Whether there is new input to hear.
    pub new: bool,
    /// Output frames for each input frame.
    pub stretch: f32,
    /// The pitch, as a multiple of every frequency.
    pub pitch: f32,
    pub size: usize,
    pub interval: usize,
}

impl Vocoder {
    pub fn new(bins: usize) -> Self {
        let bands = vec![Band::default(); bins];
        let predictions = vec![Prediction::default(); bins];
        Self {
            bands: [bands.clone(), bands],
            predictions: [predictions.clone(), predictions],
            energy: vec![0.0; bins],
            smoothed: vec![0.0; bins],
            map: vec![(0.0, 1.0); bins],
            peaks: Vec::with_capacity(bins / 2),
        }
    }

    pub fn clear(&mut self) {
        for bands in &mut self.bands {
            bands.fill(Band::default());
        }
    }

    /// The spectra from one interval ago.
    pub fn take_previous(&mut self, spectra: &[Vec<Complex32>; 2]) {
        for (bands, spectrum) in self.bands.iter_mut().zip(spectra) {
            for (band, &bin) in bands.iter_mut().zip(spectrum) {
                band.previous = bin;
            }
        }
    }

    pub fn take_input(&mut self, spectra: &[Vec<Complex32>; 2]) {
        for (bands, spectrum) in self.bands.iter_mut().zip(spectra) {
            for (band, &bin) in bands.iter_mut().zip(spectrum) {
                band.input = bin;
            }
        }
    }

    pub fn give_output(&self, spectra: &mut [Vec<Complex32>; 2]) {
        for (bands, spectrum) in self.bands.iter().zip(spectra) {
            for (band, bin) in bands.iter().zip(spectrum) {
                *bin = band.output;
            }
        }
    }

    pub fn run(&mut self, block: &Block) {
        let size = block.size as f32;
        let smoothing = size / block.interval as f32;
        if block.new {
            self.advance(size, block.interval as f32);
        }
        if block.pitch != 1.0 {
            self.smooth_energy(smoothing);
            self.find_peaks(block.pitch, size);
            self.map_peaks();
        } else {
            for bands in &mut self.bands {
                for band in bands {
                    band.energy = band.input.norm_sqr();
                }
            }
            for (b, point) in self.map.iter_mut().enumerate() {
                *point = (b as f32, 1.0);
            }
        }
        self.predict_in_time();
        self.predict_in_frequency(block.stretch, smoothing.round() as usize);
        if block.new {
            for bands in &mut self.bands {
                for band in bands {
                    band.previous = band.input;
                }
            }
        }
    }

    /// Advances what is held by one interval of each bin's own frequency.
    fn advance(&mut self, size: f32, interval: f32) {
        let first = 0.5 / size;
        let step = 1.5 / size - first;
        let turn = |frequency: f32| Complex32::cis(frequency * interval * TAU);
        for bands in &mut self.bands {
            let (mut now, by) = (turn(first), turn(step));
            for band in bands {
                band.output *= now;
                band.previous *= now;
                now *= by;
            }
        }
    }

    /// First guess: each bin turns as much as it did since the previous block.
    fn predict_in_time(&mut self) {
        for c in 0..2 {
            for b in 0..self.map.len() {
                let (at, gradient) = self.map[b];
                let energy = self.energy_at(c, at) * gradient.max(0.0);
                let input = self.at(c, at, |band| band.input);
                let previous = self.at(c, at, |band| band.previous);
                let prediction = &mut self.predictions[c][b];
                let before = prediction.energy;
                *prediction = Prediction { energy, input };
                let output = &mut self.bands[c][b].output;
                let turned = *output * (input * previous.conj());
                *output = turned / (before.max(energy) + NOISE_FLOOR);
            }
        }
    }

    /// Then each bin is set again from nearby and farther neighbours, so their phases
    /// stay in step.
    fn predict_in_frequency(&mut self, stretch: f32, far: usize) {
        let stretch = stretch.max(1.0 / CLEAN_STRETCH);
        let shuffled = stretch > CLEAN_STRETCH;
        let pick = || match shuffled {
            true => {
                let low = CLEAN_STRETCH * 2.0 - stretch;
                low + fastrand::f32() * (stretch - low)
            }
            false => stretch,
        };
        let bins = self.map.len();
        for b in 0..bins {
            let loud = usize::from(self.predictions[1][b].energy > self.predictions[0][b].energy);
            let prediction = self.predictions[loud][b];
            let input = |band: &Band| band.input;
            let mut phase = Complex32::ZERO;
            // From below.
            if b > 0 {
                let (at, step) = (self.map[b].0, pick());
                let down = self.at(loud, at - step, input);
                phase += self.bands[loud][b - 1].output * (prediction.input * down.conj());
                if b >= far {
                    let down = self.at(loud, at - far as f32 * step, input);
                    phase += self.bands[loud][b - far].output * (prediction.input * down.conj());
                }
            }
            // From above.
            if b < bins - 1 {
                let step = pick();
                let up = self.predictions[loud][b + 1];
                let down = self.at(loud, self.map[b + 1].0 - step, input);
                let twist = up.input * down.conj();
                phase += self.bands[loud][b + 1].output * twist.conj();
                if b < bins - far {
                    let up = self.predictions[loud][b + far];
                    let at = self.map[b + far].0;
                    let down = self.at(loud, at - far as f32 * step, input);
                    let twist = up.input * down.conj();
                    phase += self.bands[loud][b + far].output * twist.conj();
                }
            }
            let output = prediction.output(phase);
            self.bands[loud][b].output = output;
            // The other channel keeps its phase against the louder one.
            let quiet = 1 - loud;
            let theirs = self.predictions[quiet][b];
            let twist = theirs.input * prediction.input.conj();
            self.bands[quiet][b].output = theirs.output(output * twist);
        }
    }

    fn band(&self, channel: usize, index: isize) -> Band {
        let found = usize::try_from(index)
            .ok()
            .and_then(|i| self.bands[channel].get(i));
        found.copied().unwrap_or_default()
    }

    /// A value between two bins.
    fn at(&self, channel: usize, index: f32, of: impl Fn(&Band) -> Complex32) -> Complex32 {
        let low = index.floor();
        let below = of(&self.band(channel, low as isize));
        let above = of(&self.band(channel, low as isize + 1));
        below + (above - below) * (index - low)
    }

    fn energy_at(&self, channel: usize, index: f32) -> f32 {
        let low = index.floor();
        let below = self.band(channel, low as isize).energy;
        let above = self.band(channel, low as isize + 1).energy;
        below + (above - below) * (index - low)
    }

    /// Both channels' energy, and a smoothed copy used to find peaks.
    fn smooth_energy(&mut self, smoothing: f32) {
        let slew = 1.0 / (1.0 + smoothing * 0.5);
        self.energy.fill(0.0);
        for bands in &mut self.bands {
            for (band, total) in bands.iter_mut().zip(&mut self.energy) {
                band.energy = band.input.norm_sqr();
                *total += band.energy;
            }
        }
        self.smoothed.copy_from_slice(&self.energy);
        let mut e = 0.0;
        for _ in 0..2 {
            for value in self.smoothed.iter_mut().rev() {
                e += (*value - e) * slew;
                *value = e;
            }
            for value in &mut self.smoothed {
                e += (*value - e) * slew;
                *value = e;
            }
        }
    }

    /// Each group of bins above the smoothed energy, and where its middle should move to.
    fn find_peaks(&mut self, pitch: f32, size: f32) {
        self.peaks.clear();
        let bins = self.energy.len();
        let loud = |b: usize| self.energy[b] > self.smoothed[b];
        let mut start = 0;
        while start < bins {
            if loud(start) {
                let mut end = start;
                let (mut places, mut total) = (0.0, 0.0);
                while end < bins && loud(end) {
                    places += end as f32 * self.energy[end];
                    total += self.energy[end];
                    end += 1;
                }
                let input = places / total;
                let frequency = (input + 0.5) / size;
                let output = frequency * pitch * size - 0.5;
                self.peaks.push(Peak { input, output });
                start = end;
            }
            start += 1;
        }
    }

    /// Which input bin each output bin comes from: peaks move, the bins between stretch.
    fn map_peaks(&mut self) {
        let bins = self.map.len();
        let (Some(first), Some(last)) = (self.peaks.first(), self.peaks.last()) else {
            for (b, point) in self.map.iter_mut().enumerate() {
                *point = (b as f32, 1.0);
            }
            return;
        };
        let bottom = first.input - first.output;
        let below = (first.output.ceil() as usize).min(bins);
        for (b, point) in self.map[..below].iter_mut().enumerate() {
            *point = (b as f32 + bottom, 1.0);
        }
        for pair in self.peaks.windows(2) {
            let (before, after) = (&pair[0], &pair[1]);
            let scale = 1.0 / (after.output - before.output);
            let offset = before.input - before.output;
            let change = after.input - after.output - before.input + before.output;
            let gradient = change * scale;
            let start = before.output.ceil() as usize;
            let end = (after.output.ceil() as usize).min(bins);
            for (b, point) in self.map.iter_mut().enumerate().take(end).skip(start) {
                let r = (b as f32 - before.output) * scale;
                let h = r * r * (3.0 - 2.0 * r);
                let from = b as f32 + offset + h * change;
                *point = (from, 1.0 + 6.0 * r * (1.0 - r) * gradient);
            }
        }
        let top = last.input - last.output;
        for (b, point) in self.map.iter_mut().enumerate().skip(last.output as usize) {
            *point = (b as f32 + top, 1.0);
        }
    }
}
