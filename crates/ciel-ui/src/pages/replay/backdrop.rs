//! Replay story background: four colours from the page's artwork, hue-shifted per page,
//! as soft glows over a dark tint of the first.

use ciel_core::pictures::{Pictures, sized};
use image::RgbImage;

/// Hue in degrees, saturation and lightness from 0 to 1.
type Hsl = [f32; 3];

const FALLBACK: [Hsl; 4] = [
    [260.0, 0.61, 0.28],
    [355.0, 0.55, 0.64],
    [203.0, 0.47, 0.25],
    [25.0, 1.0, 0.74],
];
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

fn close(a: Hsl, b: Hsl) -> bool {
    let gap = (a[0] - b[0]).abs();
    gap.min(360.0 - gap) < 15.0 && (a[2] - b[2]).abs() < 0.12
}

/// A small copy of the artwork, enough to pick colours.
pub fn picture(art: &str) -> Option<RgbImage> {
    let bytes = Pictures::default().load(&sized(art, 128)).ok()?;
    Some(image::load_from_memory(&bytes).ok()?.into_rgb8())
}

/// The four most common distinct colours, as in version 2.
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

/// The background as CSS: dark first colour, four corner glows, and a shade darker toward
/// the bottom.
pub fn css(palette: &[Hsl; 4], hue: f32) -> String {
    let anchors = ["20% 25%", "80% 20%", "75% 80%", "25% 75%"];
    let glows: String = palette
        .iter()
        .zip(anchors)
        .map(|([h, s, l], at)| {
            let (h, s, l) = (
                (h + hue) % 360.0,
                (s * 1.35).min(1.0) * 100.0,
                l.clamp(0.28, 0.58) * 100.0,
            );
            format!("radial-gradient(ellipse at {at}, hsl({h} {s}% {l}% / 0.8), transparent 62%), ")
        })
        .collect();
    let [h, s, _] = palette[0];
    let (h, s) = ((h + hue) % 360.0, s * 100.0);
    format!("linear-gradient(#0002, #0006), {glows}hsl({h} {s}% 12%)")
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
        assert!(css(&found, 0.0).ends_with("12%)"));
    }
}
