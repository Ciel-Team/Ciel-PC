//! The colour a page takes from its artwork, measured as 2.x does.

use std::thread;

use anyhow::Result;
use ciel_core::pictures::{Pictures, sized};
use image::{RgbImage, imageops::FilterType::Triangle};
use slint::{Color, ComponentHandle};

use super::Screen;
use crate::{App, Look, Moving, Pages};

type Rgb = [f32; 3];

/// The size 2.x measures. Google has it ready.
const WIDTH: u32 = 60;

#[derive(Debug, PartialEq)]
struct Tint {
    ground: Rgb,
    dark: bool,
    /// The artwork's liveliest colour, unless it is all grey.
    accent: Option<Rgb>,
}

/// Back to the theme's own colours.
pub(super) fn clear(app: &App) {
    let look = app.global::<Look>();
    look.set_tinted(false);
    look.set_has_artist_color(false);
}

/// Colours the page that is open now, unless another one is by the time the cover arrives.
/// On an artist's page the sidebar's symbols follow too.
pub(super) fn paint(screen: &Screen, art: &str, artist: bool) {
    if art.is_empty() {
        return;
    }
    let (window, address) = (screen.window.clone(), sized(art, WIDTH));
    let app = window.unwrap();
    let page = app.global::<Pages>().get_page();
    thread::spawn(move || {
        let Ok(tint) = load(&address) else { return };
        let _ = window.upgrade_in_event_loop(move |app| {
            // Apple's own colours win, whichever came first.
            if app.global::<Pages>().get_page() == page && !app.global::<Moving>().get_apple() {
                put_on(&app, &tint, artist);
            }
        });
    });
}

/// Colours an artist's page as Apple does, and says whether that made it dark.
pub(super) fn dress(app: &App, ground: [u8; 3], accent: Option<[u8; 3]>) -> bool {
    let ground = ground.map(f32::from);
    let tint = Tint {
        ground,
        dark: brightness(ground) < 0.34,
        accent: accent.map(|accent| accent.map(f32::from)),
    };
    put_on(app, &tint, true);
    tint.dark
}

fn put_on(app: &App, tint: &Tint, artist: bool) {
    let look = app.global::<Look>();
    look.set_tint(color(tint.ground));
    look.set_tint_dark(tint.dark);
    look.set_tinted(true);
    if let Some(accent) = tint.accent.filter(|_| artist) {
        look.set_artist_light(color(readable(accent, false)));
        look.set_artist_dark(color(readable(accent, true)));
        look.set_has_artist_color(true);
    }
}

fn load(address: &str) -> Result<Tint> {
    let picture = image::load_from_memory(&Pictures::default().load(address)?)?;
    Ok(measure(&picture.into_rgb8()))
}

fn color([r, g, b]: Rgb) -> Color {
    Color::from_rgb_u8(r.round() as u8, g.round() as u8, b.round() as u8)
}

fn luma([r, g, b]: Rgb) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn chroma(rgb: Rgb) -> f32 {
    rgb.into_iter().fold(0.0, f32::max) - rgb.into_iter().fold(255.0, f32::min)
}

fn measure(picture: &RgbImage) -> Tint {
    let small = image::imageops::resize(picture, 8, 8, Triangle);
    let pixels: Vec<Rgb> = small.pixels().map(|p| p.0.map(f32::from)).collect();
    let mut average = [0.0; 3];
    for pixel in &pixels {
        for (sum, part) in average.iter_mut().zip(pixel) {
            *sum += part / pixels.len() as f32;
        }
    }
    let score = |rgb: &Rgb| chroma(*rgb) * (1.0 - (luma(*rgb) - 130.0).abs() / 160.0);
    let lively = pixels
        .iter()
        .filter(|rgb| chroma(**rgb) >= 24.0 && (28.0..=232.0).contains(&luma(**rgb)))
        .max_by(|a, b| score(a).total_cmp(&score(b)));
    let light = luma(average) / 255.0;
    let dark = light < 0.6;
    // Darkened, so light text stays readable on it.
    let by = (0.55 / light.max(0.05)).min(1.0) * 0.6;
    Tint {
        ground: average.map(|v| if dark { (v * by).min(90.0) } else { v }),
        dark,
        accent: lively
            .copied()
            .or_else(|| (chroma(average) >= 20.0).then_some(average)),
    }
}

/// How bright the eye sees a colour, from 0 to 1.
fn brightness(rgb: Rgb) -> f32 {
    luma(rgb.map(|v| match v / 255.0 {
        v if v <= 0.03928 => v / 12.92,
        v => ((v + 0.055) / 1.055).powf(2.4),
    }))
}

/// Blended towards white or black until it can be seen on the sidebar.
fn readable(rgb: Rgb, on_dark: bool) -> Rgb {
    let seen = match on_dark {
        true => brightness(rgb) >= 0.08,
        false => brightness(rgb) <= 0.65,
    };
    if seen {
        return rgb;
    }
    let to = if on_dark { 255.0 } else { 0.0 };
    let enough = |rgb| match on_dark {
        true => brightness(rgb) >= 0.22,
        false => brightness(rgb) <= 0.38,
    };
    (0..9)
        .map(|step| 0.15 + 0.1 * step as f32)
        .map(|t| rgb.map(|v| v + (to - v) * t))
        .find(|rgb| enough(*rgb))
        .unwrap_or([to; 3])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(rgb: [u8; 3]) -> Tint {
        measure(&RgbImage::from_pixel(60, 60, image::Rgb(rgb)))
    }

    #[test]
    fn a_page_takes_its_covers_colour() {
        let red = plain([200, 20, 20]);
        assert!(red.dark && red.accent == Some([200.0, 20.0, 20.0]));
        // Never brighter than light text can stand on.
        assert!(red.ground[0] <= 90.0 && red.ground[0] > red.ground[1]);
        let white = plain([250, 250, 250]);
        assert_eq!((white.dark, white.accent), (false, None));
        assert!((white.ground[0] - 250.0).abs() < 0.01);
    }

    #[test]
    fn symbols_stay_readable_on_the_sidebar() {
        let (navy, cream) = ([10.0, 10.0, 60.0], [250.0, 245.0, 200.0]);
        assert_eq!(readable(navy, false), navy);
        assert!(brightness(readable(navy, true)) >= 0.22);
        assert_eq!(readable(cream, true), cream);
        assert!(brightness(readable(cream, false)) <= 0.38);
    }
}
