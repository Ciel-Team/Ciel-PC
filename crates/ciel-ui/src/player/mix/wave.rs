//! A song's waveform as on a DJ deck: lows, mids and highs in the artwork's colours.

use std::io::Cursor;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use ciel_audio::{
    Frame,
    automix::{Camelot, bands},
};
use ciel_core::pictures::{Pictures, sized};
use image::{ImageFormat, RgbImage, Rgba, RgbaImage, imageops::FilterType::Triangle};

type Rgb = [f32; 3];
/// The lows', the middles' and the highs' colours.
pub type Palette = [Rgb; 3];

/// Twice the size it is shown at, for sharp screens.
const WIDTH: u32 = 960;
const HEIGHT: u32 = 220;
/// How much of the song is shown on each side of the mix, as a share of the mix.
pub const CONTEXT: f64 = 0.24;
const REACH: f32 = 0.86;
const SILENT: f32 = 0.32;
/// Where the bass goes from one song to the other.
const SWAP: f64 = 0.5;

pub const DEFAULT: Palette = [
    [46.0, 69.0, 230.0],
    [224.0, 139.0, 53.0],
    [241.0, 221.0, 196.0],
];
const GREY: Palette = [
    [125.0, 125.0, 134.0],
    [185.0, 185.0, 194.0],
    [242.0, 242.0, 245.0],
];
/// Colours duller than this count as grey.
const COLOURFUL: f32 = 0.14;
const LEAST_HUE_GAP: f32 = 35.0;
const KEY_HUES: [f32; 12] = [
    165.0, 135.0, 100.0, 55.0, 30.0, 10.0, 345.0, 310.0, 280.0, 245.0, 215.0, 190.0,
];

/// One deck: the stretch of a song that is mixed, and which side of the mix it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    pub from: f64,
    pub to: f64,
    /// The whole song's length, or 0 when nobody knows.
    pub seconds: f64,
    pub leaving: bool,
    /// The bass is handed over halfway.
    pub swaps: bool,
}

impl Stretch {
    /// The waveform as a PNG the page can show.
    pub fn draw(&self, song: &[Frame], palette: &Palette) -> String {
        let span = (self.to - self.from).max(0.5);
        let shown = self.from - span * CONTEXT;
        let a_pixel = span * (1.0 + 2.0 * CONTEXT) / f64::from(WIDTH);
        let start = shown.max(0.0);
        let mut end = self.to + span * CONTEXT;
        if self.seconds > 0.0 {
            end = end.min(self.seconds);
        }
        let bins = bands(song, start, end);
        let a_bin = (end - start) / bins.len().max(1) as f64;

        let mut picture = RgbaImage::new(WIDTH, HEIGHT);
        let middle = HEIGHT as f32 / 2.0;
        for x in 0..WIDTH {
            let seconds = (f64::from(x) + 0.5) * a_pixel;
            let at = shown + seconds - start;
            let first = (at - a_pixel / 2.0) / a_bin;
            let last = (at + a_pixel / 2.0) / a_bin;
            if last < 0.0 || first >= bins.len() as f64 {
                continue;
            }
            let last = (last.ceil() as usize).clamp(1, bins.len());
            let first = (first.max(0.0) as usize).min(last - 1);
            let mut tall = bins[first..last].iter().fold([0.0_f32; 3], |tall, bin| {
                [0, 1, 2].map(|band| tall[band].max(bin[band]))
            });
            let (alpha, lows) = self.look((seconds - span * CONTEXT) / span);
            if !lows {
                tall[0] = 0.0;
            }
            for y in 0..HEIGHT {
                let away = (y as f32 + 0.5 - middle).abs();
                // Colours keep their share of the pixel until the end.
                let mut over = [0.0_f32; 4];
                for (band, [r, g, b]) in palette.iter().enumerate() {
                    let edge = tall[band] * middle * REACH;
                    let cover = (edge - away + 0.5).clamp(0.0, 1.0) * alpha;
                    for (below, part) in over.iter_mut().zip([*r, *g, *b, 255.0]) {
                        *below = part * cover + *below * (1.0 - cover);
                    }
                }
                let [r, g, b, a] = over;
                if a > 0.0 {
                    let part = |c: f32| (c * 255.0 / a).round() as u8;
                    picture.put_pixel(x, y, Rgba([part(r), part(g), part(b), a.round() as u8]));
                }
            }
        }
        let mut png = Cursor::new(Vec::new());
        // Writing to memory only fails if memory runs out.
        let _ = picture.write_to(&mut png, ImageFormat::Png);
        format!(
            "data:image/png;base64,{}",
            STANDARD.encode(png.into_inner())
        )
    }

    /// How strong the song is drawn at point `mixed` of the mix, and whether its bass
    /// plays there.
    fn look(&self, mixed: f64) -> (f32, bool) {
        let silent = if self.leaving {
            mixed > 1.0
        } else {
            mixed < 0.0
        };
        if silent {
            return (SILENT, true);
        }
        if !(0.0..=1.0).contains(&mixed) {
            return (1.0, true);
        }
        let (rising, falling) = (mixed as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
        let level = if self.leaving { falling } else { rising };
        let lows = !self.swaps || (mixed < SWAP) == self.leaving;
        (0.55 + 0.45 * level, lows)
    }
}

/// The colours a song's sound takes from its artwork.
pub fn palette(art: Option<&str>) -> Palette {
    let loaded = art.and_then(|art| Pictures::default().load(&sized(art, 60)).ok());
    let picture = loaded.and_then(|bytes| image::load_from_memory(&bytes).ok());
    picture.map_or(DEFAULT, |picture| colours(&picture.into_rgb8()))
}

fn colours(picture: &RgbImage) -> Palette {
    let small = image::imageops::resize(picture, 16, 16, Triangle);
    let pixels: Vec<Rgb> = small
        .pixels()
        .map(|p| hsv(p.0.map(|v| f32::from(v) / 255.0)))
        .collect();
    let score = |[_, s, v]: Rgb| s * (0.4 + v);
    let vivid = pixels.iter().copied();
    let vivid = vivid.max_by(|a, b| score(*a).total_cmp(&score(*b)));
    let Some([hue, saturation, _]) = vivid.filter(|[_, s, _]| *s >= COLOURFUL) else {
        return GREY;
    };
    let gap = |other: f32| {
        let gap = (other - hue).abs() % 360.0;
        gap.min(360.0 - gap)
    };
    let contrast = pixels
        .iter()
        .filter(|[h, s, _]| *s >= COLOURFUL && gap(*h) >= LEAST_HUE_GAP)
        .max_by(|a, b| (gap(a[0]) * a[1]).total_cmp(&(gap(b[0]) * b[1])));
    let other = contrast.map_or((hue + 40.0) % 360.0, |[h, _, _]| *h);
    [
        rgb([hue, saturation.clamp(0.55, 0.9), 0.88]),
        rgb([other, 0.62, 0.95]),
        rgb([hue, 0.16, 1.0]),
    ]
}

/// A colour as CSS writes it.
pub fn css([r, g, b]: Rgb) -> String {
    format!(
        "rgb({},{},{})",
        r.round() as u8,
        g.round() as u8,
        b.round() as u8
    )
}

/// A key's colour on the Camelot wheel.
pub fn key_color(key: Camelot) -> String {
    let hue = KEY_HUES[usize::from(key.num.clamp(1, 12)) - 1];
    css(rgb(match key.letter {
        'A' => [hue, 0.32, 0.93],
        _ => [hue, 0.62, 0.9],
    }))
}

/// Hue in degrees, saturation and value from 0 to 1.
fn hsv([r, g, b]: Rgb) -> Rgb {
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let spread = most - least;
    let hue = if spread == 0.0 {
        0.0
    } else if most == r {
        60.0 * ((g - b) / spread)
    } else if most == g {
        60.0 * ((b - r) / spread + 2.0)
    } else {
        60.0 * ((r - g) / spread + 4.0)
    };
    let saturation = if most == 0.0 { 0.0 } else { spread / most };
    [hue.rem_euclid(360.0), saturation, most]
}

/// Back to 0-255.
fn rgb([h, s, v]: Rgb) -> Rgb {
    [5.0, 3.0, 1.0].map(|n: f32| {
        let k = (n + h / 60.0) % 6.0;
        (v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_come_from_the_artwork() {
        assert_eq!(rgb([120.0, 1.0, 1.0]), [0.0, 255.0, 0.0]);
        assert_eq!(hsv([0.0, 0.0, 1.0]), [240.0, 1.0, 1.0]);
        let grey = RgbImage::from_pixel(16, 16, image::Rgb([90, 90, 90]));
        assert_eq!(colours(&grey), GREY);
        let red = RgbImage::from_pixel(16, 16, image::Rgb([200, 20, 20]));
        let [low, _, _] = colours(&red);
        assert!(low[0] > 2.0 * low[1]);
    }

    #[test]
    fn the_bass_changes_hands_halfway() {
        let leaving = Stretch {
            from: 10.0,
            to: 20.0,
            seconds: 200.0,
            leaving: true,
            swaps: true,
        };
        assert_eq!(leaving.look(-0.1), (1.0, true));
        assert!(leaving.look(0.4).1 && !leaving.look(0.6).1);
        assert_eq!(leaving.look(1.1), (SILENT, true));
        let coming = Stretch {
            leaving: false,
            ..leaving
        };
        assert!(!coming.look(0.4).1 && coming.look(0.6).1);
        assert_eq!(coming.look(-0.1).0, SILENT);
    }
}
