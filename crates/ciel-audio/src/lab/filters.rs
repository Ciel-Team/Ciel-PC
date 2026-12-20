//! The small parts Audio Lab is made of, each as the browser defines it, since 2.x's
//! sound is the browser's.

use std::f32::consts::PI;

use crate::RATE;

const FS: f32 = RATE as f32;

/// A value that follows its target as the browser's `setTargetAtTime` does.
#[derive(Clone, Copy, Debug)]
pub struct Glide {
    pub now: f32,
    pub goal: f32,
    step: f32,
}

impl Glide {
    /// `seconds` is the time to come about two thirds of the way.
    pub fn new(value: f32, seconds: f32) -> Self {
        Self {
            now: value,
            goal: value,
            step: 1.0 - (-1.0 / (seconds * FS)).exp(),
        }
    }

    pub fn next(&mut self) -> f32 {
        self.now += (self.goal - self.now) * self.step;
        self.now
    }

    /// Moves on by many moments at once.
    pub fn skip(&mut self, frames: usize) -> f32 {
        let left = (1.0 - self.step).powi(frames as i32);
        self.now = self.goal + (self.now - self.goal) * left;
        self.now
    }
}

/// Feedforward and feedback, divided through so the first feedback is 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub b: [f32; 3],
    pub a: [f32; 3],
}

impl Shape {
    pub const FLAT: Self = Self {
        b: [1.0, 0.0, 0.0],
        a: [1.0, 0.0, 0.0],
    };

    fn of(b: [f32; 3], a: [f32; 3]) -> Self {
        Self {
            b: b.map(|v| v / a[0]),
            a: a.map(|v| v / a[0]),
        }
    }

    /// The browser's peaking `BiquadFilterNode`.
    pub fn peaking(hz: f32, q: f32, db: f32) -> Self {
        let a = 10f32.powf(db / 40.0);
        let w = 2.0 * PI * hz.min(FS * 0.45) / FS;
        let (sin, cos) = w.sin_cos();
        let alpha = sin / (2.0 * q);
        Self::of(
            [1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a],
            [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a],
        )
    }

    /// The browser's highpass, whose Q is in decibels.
    pub fn highpass(hz: f32, q_db: f32) -> Self {
        let w = 2.0 * PI * hz.min(FS * 0.45) / FS;
        let (sin, cos) = w.sin_cos();
        let alpha = sin / (2.0 * 10f32.powf(q_db / 20.0));
        Self::of(
            [(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0],
            [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
        )
    }

    /// The tone shelves, with a Q of their own, as 2.x's `shelfCoefficients`.
    pub fn shelf(high: bool, hz: f32, db: f32, q: f32) -> Self {
        if db.abs() < 0.001 {
            return Self::FLAT;
        }
        let a = 10f32.powf(db / 40.0);
        let w = 2.0 * PI * hz.min(FS * 0.45) / FS;
        let (sin, c) = w.sin_cos();
        let beta = a.sqrt() * sin / q;
        let (p, m) = (a + 1.0, a - 1.0);
        if high {
            Self::of(
                [
                    a * (p + m * c + beta),
                    -2.0 * a * (m + p * c),
                    a * (p + m * c - beta),
                ],
                [p - m * c + beta, 2.0 * (m - p * c), p - m * c - beta],
            )
        } else {
            Self::of(
                [
                    a * (p - m * c + beta),
                    2.0 * a * (m - p * c),
                    a * (p - m * c - beta),
                ],
                [p + m * c + beta, -2.0 * (m + p * c), p + m * c - beta],
            )
        }
    }

    /// A first-order filter: `b0 + b1·z⁻¹` over `1 + a1·z⁻¹`.
    pub fn first(b0: f32, b1: f32, a1: f32) -> Self {
        Self {
            b: [b0, b1, 0.0],
            a: [1.0, a1, 0.0],
        }
    }

    /// How much it lets through at `hz`.
    #[cfg(test)]
    pub fn gain_at(&self, hz: f32) -> f32 {
        let w = 2.0 * PI * hz / FS;
        let at = |c: [f32; 3]| {
            let re = c[0] + c[1] * w.cos() + c[2] * (2.0 * w).cos();
            let im = -c[1] * w.sin() - c[2] * (2.0 * w).sin();
            (re * re + im * im).sqrt()
        };
        at(self.b) / at(self.a)
    }
}

/// One channel through a `Shape`, keeping what it heard last.
#[derive(Clone, Copy, Debug, Default)]
pub struct Filter {
    x: [f32; 2],
    y: [f32; 2],
}

impl Filter {
    pub fn run(&mut self, shape: &Shape, x: f32) -> f32 {
        let Shape { b, a } = shape;
        let y =
            b[0] * x + b[1] * self.x[0] + b[2] * self.x[1] - a[1] * self.y[0] - a[2] * self.y[1];
        self.x = [x, self.x[0]];
        // Tiny numbers slow the processor down, and nobody hears them.
        self.y = [if y.abs() < 1e-20 { 0.0 } else { y }, self.y[0]];
        y
    }
}

/// A delay of any length up to its room, between samples as the browser's `DelayNode`.
#[derive(Clone, Debug)]
pub struct Delay {
    line: Vec<f32>,
    at: usize,
}

impl Delay {
    pub fn new(longest: f32) -> Self {
        Self {
            line: vec![0.0; (longest * FS) as usize + 2],
            at: 0,
        }
    }

    pub fn run(&mut self, x: f32, seconds: f32) -> f32 {
        let length = self.line.len();
        self.line[self.at] = x;
        let back = (seconds * FS).clamp(0.0, (length - 2) as f32);
        let whole = back.floor();
        let part = back - whole;
        let index = |n: usize| self.line[(self.at + length - n) % length];
        let y = index(whole as usize) * (1.0 - part) + index(whole as usize + 1) * part;
        self.at = (self.at + 1) % length;
        y
    }

    pub fn clear(&mut self) {
        self.line.fill(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_filter_does_what_the_browser_says() {
        let peak = Shape::peaking(1000.0, 1.0, 6.0);
        assert!((20.0 * peak.gain_at(1000.0).log10() - 6.0).abs() < 0.01);
        assert!((peak.gain_at(20.0) - 1.0).abs() < 0.01);
        let low = Shape::shelf(false, 250.0, -5.0, 0.5);
        assert!((20.0 * low.gain_at(10.0).log10() + 5.0).abs() < 0.05);
        assert!((low.gain_at(15000.0) - 1.0).abs() < 0.01);
        let high = Shape::shelf(true, 4000.0, 4.0, 0.9);
        assert!((20.0 * high.gain_at(20000.0).log10() - 4.0).abs() < 0.1);
        let cut = Shape::highpass(180.0, 0.707);
        assert!(cut.gain_at(10.0) < 0.01 && (cut.gain_at(5000.0) - 1.0).abs() < 0.01);
        assert_eq!(Shape::shelf(true, 4000.0, 0.0, 0.5), Shape::FLAT);
    }

    #[test]
    fn a_delay_reaches_between_samples() {
        let mut delay = Delay::new(0.01);
        let heard: Vec<f32> = (0..4)
            .map(|n| delay.run(if n == 0 { 1.0 } else { 0.0 }, 1.5 / FS))
            .collect();
        let expected = [0.0, 0.5, 0.5, 0.0];
        assert!(
            heard
                .iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() < 1e-5),
            "{heard:?}"
        );
    }

    #[test]
    fn a_glide_comes_two_thirds_of_the_way_in_its_time() {
        let mut glide = Glide::new(0.0, 0.025);
        glide.goal = 1.0;
        let mut copy = glide;
        let frames = (0.025 * FS) as usize;
        (0..frames).for_each(|_| _ = glide.next());
        assert!((glide.now - (1.0 - (-1f32).exp())).abs() < 0.01);
        assert!((copy.skip(frames) - glide.now).abs() < 1e-4);
    }
}
