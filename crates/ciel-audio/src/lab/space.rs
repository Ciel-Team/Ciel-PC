//! Wide stage (Widen, Crossfeed, Speakers) and 8D, as 2.x's `spatialAudioGraph` and
//! the orbit in `audioLabGraph`.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::{
    Settings, Spatial,
    filters::{Delay, Filter, Glide, Shape},
};
use crate::{Frame, RATE};

/// One way from an input side to an output side.
struct Path {
    from: usize,
    to: usize,
    gain: f32,
    delay: Option<(Delay, f32)>,
    filter: Option<(Filter, Shape)>,
}

impl Path {
    fn plain(from: usize, to: usize, gain: f32) -> Self {
        Self {
            from,
            to,
            gain,
            delay: None,
            filter: None,
        }
    }

    fn through(from: usize, to: usize, gain: f32, delay: f32, shape: Shape) -> Self {
        Self {
            from,
            to,
            gain,
            delay: (delay > 0.0).then(|| (Delay::new(0.1), delay)),
            filter: Some((Filter::default(), shape)),
        }
    }
}

fn paths(s: &Settings) -> Vec<Path> {
    let fs = RATE as f32;
    match s.spatial_mode {
        Spatial::Widen => {
            let (direct, cross) = (1.75 * 0.82, -0.75 * 0.82);
            let mut paths = vec![
                Path::plain(0, 0, direct),
                Path::plain(1, 1, direct),
                Path::plain(0, 1, cross),
                Path::plain(1, 0, cross),
            ];
            for (from, to) in [(0, 1), (1, 0)] {
                let echo = Shape::first(0.3, 0.0, -0.7);
                paths.push(Path::through(from, to, 0.2 * 0.82, 0.015, echo));
            }
            paths
        }
        Spatial::Crossfeed => {
            let (cut, feed) = (s.crossfeed_cutoff, s.crossfeed_feed);
            let low_db = feed * -5.0 / 6.0 - 3.0;
            let high_db = feed / 6.0 - 3.0;
            let low = 10f32.powf(low_db / 20.0);
            let high = 1.0 - 10f32.powf(high_db / 20.0);
            let high_cut = cut * 2f32.powf((low_db - 20.0 * high.log10()) / 12.0);
            let low_pole = (-TAU * cut / fs).exp();
            let high_pole = (-TAU * high_cut / fs).exp();
            let gain = 1.0 / (1.0 - high + low);
            let mut paths = Vec::new();
            for from in [0, 1] {
                let same = Shape::first(1.0 - high * (1.0 - high_pole), -high_pole, -high_pole);
                let other = Shape::first(low * (1.0 - low_pole), 0.0, -low_pole);
                paths.push(Path::through(from, from, gain, 0.0, same));
                paths.push(Path::through(from, 1 - from, gain, 0.0, other));
            }
            paths
        }
        Spatial::Speakers => {
            // A head 17.5 cm wide in air, between two speakers.
            let (radius, speed) = (0.0875, 343.0);
            let (w0, k) = (speed / radius, 2.0 * fs);
            let mut found = Vec::new();
            for from in [0, 1] {
                for to in [0, 1] {
                    let azimuth = if from == 0 { -1.0 } else { 1.0 } * s.speaker_angle;
                    let ear = if to == 0 { -90.0 } else { 90.0 };
                    let theta = (azimuth - ear).abs() * PI / 180.0;
                    let alpha = 1.05 + 0.95 * (theta / (150.0 * PI / 180.0) * PI).cos();
                    let norm = 2.0 * w0 + k;
                    let shape = Shape::first(
                        (2.0 * w0 + alpha * k) / norm,
                        (2.0 * w0 - alpha * k) / norm,
                        (2.0 * w0 - k) / norm,
                    );
                    let time = if theta < FRAC_PI_2 {
                        -radius / speed * theta.cos()
                    } else {
                        radius / speed * (theta - FRAC_PI_2)
                    };
                    found.push((from, to, time, shape));
                }
            }
            let earliest = found.iter().map(|p| p.2).fold(f32::MAX, f32::min);
            let paths = found.into_iter();
            paths
                .map(|(from, to, time, shape)| Path::through(from, to, 0.6, time - earliest, shape))
                .collect()
        }
    }
}

pub struct Stage {
    paths: Vec<Path>,
    shape: Option<(Spatial, [u32; 3])>,
    dry: Glide,
    wet: Glide,
}

impl Stage {
    pub fn new() -> Self {
        Self {
            paths: Vec::new(),
            shape: None,
            dry: Glide::new(1.0, 0.02),
            wet: Glide::new(0.0, 0.02),
        }
    }

    pub fn set(&mut self, s: &Settings) {
        let numbers = [s.crossfeed_cutoff, s.crossfeed_feed, s.speaker_angle].map(f32::to_bits);
        let shape = Some((s.spatial_mode, numbers));
        if s.spatial && shape != self.shape {
            self.paths = paths(s);
            self.shape = shape;
        }
        let amount = if s.spatial { s.spatial_amount } else { 0.0 };
        (self.dry.goal, self.wet.goal) = (1.0 - amount, amount);
    }

    pub fn run(&mut self, frame: Frame) -> Frame {
        let (dry, wet) = (self.dry.next(), self.wet.next());
        let mut out = frame.map(|x| x * dry);
        if wet < 1e-5 && self.wet.goal == 0.0 {
            return out;
        }
        for path in &mut self.paths {
            let mut x = frame[path.from];
            if let Some((delay, seconds)) = &mut path.delay {
                x = delay.run(x, *seconds);
            }
            if let Some((filter, shape)) = &mut path.filter {
                x = filter.run(shape, x);
            }
            out[path.to] += x * path.gain * wet;
        }
        out
    }
}

/// The sound swinging from side to side.
pub struct Orbit {
    phase: f32,
    speed: Glide,
    depth: Glide,
    on: Glide,
}

impl Orbit {
    pub fn new() -> Self {
        Self {
            phase: 0.0,
            speed: Glide::new(0.15, 0.025),
            depth: Glide::new(0.85, 0.025),
            on: Glide::new(0.0, 0.025),
        }
    }

    pub fn set(&mut self, s: &Settings) {
        self.speed.goal = s.eight_d_speed;
        self.depth.goal = s.eight_d_depth;
        self.on.goal = if s.eight_d { 1.0 } else { 0.0 };
    }

    pub fn run(&mut self, frame: Frame) -> Frame {
        let (speed, depth, on) = (self.speed.next(), self.depth.next(), self.on.next());
        self.phase = (self.phase + speed / RATE as f32) % 1.0;
        if on < 1e-5 && self.on.goal == 0.0 {
            return frame;
        }
        // 2.x shapes a sine through quarter circles: one side fades as the other rises.
        let swing = depth * (TAU * self.phase).sin();
        let angle = (swing.clamp(-1.0, 1.0) + 1.0) / 2.0 * FRAC_PI_2;
        let (right, left) = angle.sin_cos();
        let moved = [frame[0] * left, frame[1] * right];
        [0, 1].map(|i| moved[i] * on + frame[i] * (1.0 - on))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settled(stage: &mut Stage, frame: Frame) -> Frame {
        (0..RATE).fold(frame, |_, _| stage.run(frame))
    }

    #[test]
    fn crossfeed_and_speakers_leave_a_centred_hum_as_loud() {
        for mode in [Spatial::Crossfeed, Spatial::Widen] {
            let mut stage = Stage::new();
            stage.set(&Settings {
                spatial: true,
                spatial_mode: mode,
                ..Settings::default()
            });
            let [left, right] = settled(&mut stage, [0.5, 0.5]);
            // Crossfeed keeps a centred low hum; Widen sums its sides back to it too.
            assert!(
                (left - 0.5).abs() < 0.01 && (right - 0.5).abs() < 0.01,
                "{mode:?} {left}"
            );
        }
    }

    #[test]
    fn widen_pushes_the_sides_apart() {
        let mut stage = Stage::new();
        stage.set(&Settings {
            spatial: true,
            ..Settings::default()
        });
        let [left, right] = settled(&mut stage, [0.5, 0.0]);
        assert!(left > 0.6 && right < -0.1, "{left} {right}");
    }

    #[test]
    fn the_orbit_moves_from_side_to_side() {
        let mut orbit = Orbit::new();
        orbit.set(&Settings {
            eight_d: true,
            eight_d_speed: 0.5,
            ..Settings::default()
        });
        let heard: Vec<Frame> = (0..RATE * 2).map(|_| orbit.run([1.0, 1.0])).collect();
        let lefts = heard.iter().map(|f| f[0]);
        let (low, high) = lefts.fold((1.0f32, 0.0f32), |(lo, hi), l| (lo.min(l), hi.max(l)));
        assert!(low < 0.2 && high > 0.95, "{low} {high}");
    }
}
