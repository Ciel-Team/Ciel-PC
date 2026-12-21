//! The story's backdrop, as 2.x's `ReplayBackdrop`: four colours from the page's artwork,
//! turned by the page's hue, as soft glows over a dark wash of the first.

use ciel_core::pictures::{Pictures, sized};
use image::RgbImage;
use slint::{Image, Rgb8Pixel, SharedPixelBuffer};

/// Hue in degrees, saturation and lightness from 0 to 1.
type Hsl = [f32; 3];

const FALLBACK: [Hsl; 4] = [
    [260.0, 0.61, 0.28],
    [355.0, 0.55, 0.64],
    [203.0, 0.47, 0.25],
    [25.0, 1.0, 0.74],
];
/// Small, as the glows are soft: Slint stretches it smoothly.
const WIDTH: u32 = 96;
const HEIGHT: u32 = 60;

fn hsl([r, g, b]: [f32; 3]) -> Hsl {
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let (spread, light) = (most - least, (most + least) / 2.0);
    if spread == 0.0 {
        return [0.0, 0.0, light];
    }
    let hue = if most == r {
        (g - b) / spread + if g < b { 6.0 } else { 0.0 }
    } else if most == g {
        (b - r) / spread + 2.0
    } else {
        (r - g) / spread + 4.0
    };
    [
        hue * 60.0,
        spread / (1.0 - (2.0 * light - 1.0).abs()),
        light,
    ]
}

fn rgb([h, s, l]: Hsl) -> [f32; 3] {
    let a = s * l.min(1.0 - l);
    [0.0, 8.0, 4.0].map(|n: f32| {
        let k = (n + h / 30.0) % 12.0;
        l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    })
}

fn close(a: Hsl, b: Hsl) -> bool {
    let gap = (a[0] - b[0]).abs();
    gap.min(360.0 - gap) < 15.0 && (a[2] - b[2]).abs() < 0.12
}

/// The artwork, small: enough to find its colours.
pub fn picture(art: &str) -> Option<RgbImage> {
    let bytes = Pictures::default().load(&sized(art, 128)).ok()?;
    Some(image::load_from_memory(&bytes).ok()?.into_rgb8())
}

/// The four most common distinct colours, as 2.x's `paletteFromPixels` picks them.
pub fn palette(picture: &RgbImage) -> [Hsl; 4] {
    let small = image::imageops::thumbnail(picture, 32, 32);
    let mut buckets: Vec<([u8; 3], u32)> = Vec::new();
    for pixel in small.pixels() {
        let key = pixel
            .0
            .map(|v| ((f32::from(v) / 16.0).round() * 16.0).min(255.0) as u8);
        match buckets.iter_mut().find(|(k, _)| *k == key) {
            Some((_, count)) => *count += 1,
            None => buckets.push((key, 1)),
        }
    }
    buckets.sort_by_key(|bucket| std::cmp::Reverse(bucket.1));
    let ranked: Vec<Hsl> = buckets
        .iter()
        .map(|(c, _)| hsl(c.map(|v| f32::from(v) / 255.0)))
        .collect();
    let lively: Vec<Hsl> = ranked
        .iter()
        .copied()
        .filter(|[_, s, l]| *s > 0.15 && *l > 0.12 && *l < 0.88)
        .collect();
    let mut distinct: Vec<Hsl> = Vec::new();
    for colour in if lively.is_empty() { &ranked } else { &lively } {
        if !distinct.iter().any(|other| close(*colour, *other)) {
            distinct.push(*colour);
        }
        if distinct.len() == 4 {
            break;
        }
    }
    if distinct.is_empty() {
        return FALLBACK;
    }
    let first = distinct.clone();
    let mut step = 1;
    while distinct.len() < 4 {
        let [h, s, l] = first[(step - 1) % first.len()];
        let lighter = (l + 0.12 * step as f32).clamp(0.2, 0.7);
        distinct.push([(h + 24.0 * step as f32) % 360.0, s, lighter]);
        step += 1;
    }
    [distinct[0], distinct[1], distinct[2], distinct[3]]
}

pub fn fallback() -> [Hsl; 4] {
    FALLBACK
}

/// Paints the backdrop: the first colour dark beneath, the four as glows at the corners,
/// and a shade deepening downwards.
pub fn paint(palette: &[Hsl; 4], hue: f32) -> Image {
    let turn = |[h, s, l]: Hsl| rgb([(h + hue) % 360.0, (s * 1.35).min(1.0), l.clamp(0.28, 0.58)]);
    let [h, s, _] = palette[0];
    let base = rgb([(h + hue) % 360.0, s, 0.12]);
    let glows: Vec<([f32; 3], f32, f32)> = palette
        .iter()
        .zip([(0.2, 0.25), (0.8, 0.2), (0.75, 0.8), (0.25, 0.75)])
        .map(|(colour, (x, y))| (turn(*colour), x, y))
        .collect();
    let mut buffer = SharedPixelBuffer::<Rgb8Pixel>::new(WIDTH, HEIGHT);
    let (w, h) = (WIDTH as f32, HEIGHT as f32);
    for (at, pixel) in buffer.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (
            (at as u32 % WIDTH) as f32 / w,
            (at as u32 / WIDTH) as f32 / h,
        );
        let mut colour = base;
        // Painted bottom layer first: the first glow is on top, as in CSS.
        for (glow, gx, gy) in glows.iter().rev() {
            // An ellipse reaching the farthest corner, fading out by 62% of the way.
            let (rx, ry) = (gx.max(1.0 - gx) * 1.414, gy.max(1.0 - gy) * 1.414);
            let reach = (((x - gx) / rx).powi(2) + ((y - gy) / ry).powi(2)).sqrt();
            let alpha = 0.8 * (1.0 - reach / 0.62).max(0.0);
            colour = [0, 1, 2].map(|c| colour[c] + (glow[c] - colour[c]) * alpha);
        }
        let shade = 0.13 + 0.27 * y;
        let [r, g, b] =
            colour.map(|c| ((c * (1.0 - shade)) * 255.0).round().clamp(0.0, 255.0) as u8);
        *pixel = Rgb8Pixel { r, g, b };
    }
    Image::from_rgb8(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_red_and_blue_picture_gives_red_and_blue_first() {
        let picture = RgbImage::from_fn(32, 32, |x, _| {
            image::Rgb(if x < 20 { [220, 30, 30] } else { [30, 60, 220] })
        });
        let found = palette(&picture);
        assert!(found[0][0] < 10.0 || found[0][0] > 350.0, "{found:?}");
        assert!((found[1][0] - 226.0).abs() < 10.0, "{found:?}");
        assert_eq!(palette(&RgbImage::new(4, 4)).len(), 4);
        let back = rgb(hsl([0.2, 0.4, 0.6]));
        assert!(
            back.iter()
                .zip([0.2, 0.4, 0.6])
                .all(|(a, b)| (a - b).abs() < 1e-4)
        );
    }
}
