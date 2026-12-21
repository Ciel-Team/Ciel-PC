//! Artwork sharpening: Real-ESRGAN (realesr-general-x4v3) makes a small cover four times
//! larger and cleaner. Only when the model is installed (Settings, AI Models) and the
//! cover came much smaller than it is shown; the original file is never changed.

use anyhow::{Result, ensure};
use image::RgbImage;

use crate::models::{self, SHARPEN, SHARPEN_WEIGHTS};

/// The model's fixed square, in and out.
const TILE: u32 = 128;
const SCALE: u32 = 4;
/// Covers up to this side are sharpened: four tiles at most.
const LARGEST: u32 = 2 * TILE;

/// Whether a cover `width` × `height` shown `wanted` pixels wide is worth sharpening.
pub fn worth(width: u32, height: u32, wanted: u32) -> bool {
    let side = width.max(height);
    side <= LARGEST
        && wanted as f32 >= side as f32 * 1.5
        && models::installed(&[&SHARPEN.file, &SHARPEN_WEIGHTS])
}

// shortcut: tiles meet without overlap, so a seam can show on covers over 128 px; overlap them if it does.
pub fn sharpen(picture: &RgbImage) -> Result<RgbImage> {
    let (width, height) = picture.dimensions();
    ensure!(width > 0 && height > 0, "an empty picture");
    let mut out = RgbImage::new(width * SCALE, height * SCALE);
    let side = TILE as usize;
    for top in (0..height).step_by(side) {
        for left in (0..width).step_by(side) {
            // Planes of red, green and blue, 0 to 1; past the edge, the edge again.
            let mut input = vec![0f32; 3 * side * side];
            for y in 0..TILE {
                for x in 0..TILE {
                    let pixel =
                        picture.get_pixel((left + x).min(width - 1), (top + y).min(height - 1));
                    for c in 0..3 {
                        input[(c * side + y as usize) * side + x as usize] =
                            pixel.0[c] as f32 / 255.0;
                    }
                }
            }
            let answer = SHARPEN.run(vec![1, 3, side, side], input)?;
            let plane = (side * SCALE as usize).pow(2);
            let grown = answer.first().filter(|grown| grown.len() == 3 * plane);
            let Some(grown) = grown else {
                anyhow::bail!("the sharpening model answered oddly")
            };
            let across = side * SCALE as usize;
            for y in 0..TILE * SCALE {
                for x in 0..TILE * SCALE {
                    let (to_x, to_y) = (left * SCALE + x, top * SCALE + y);
                    if to_x >= out.width() || to_y >= out.height() {
                        continue;
                    }
                    let at = y as usize * across + x as usize;
                    let value =
                        |c: usize| (grown[c * plane + at].clamp(0.0, 1.0) * 255.0).round() as u8;
                    out.put_pixel(to_x, to_y, image::Rgb([value(0), value(1), value(2)]));
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the model in the development profile"]
    fn a_small_picture_comes_back_four_times_larger() {
        let profile = std::path::PathBuf::from(std::env::var("APPDATA").unwrap())
            .join("app.ciel.haze.preview.project");
        models::find_in(&profile);
        let sky = image::open(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/brand/ciel-original.png"
        ))
        .unwrap()
        .into_rgb8();
        let small = image::imageops::crop_imm(&sky, 0, 0, 100, 100).to_image();
        let started = std::time::Instant::now();
        let sharp = sharpen(&small).unwrap();
        println!("100 x 100 sharpened in {:?}", started.elapsed());
        assert_eq!(sharp.dimensions(), (400, 400));
        // Close to the original, scaled.
        let (a, b) = (small.get_pixel(50, 50).0, sharp.get_pixel(201, 201).0);
        assert!(
            (0..3).all(|c| (a[c] as i32 - b[c] as i32).abs() < 40),
            "{a:?} vs {b:?}"
        );
        assert!(worth(100, 100, 300));
    }

    #[test]
    fn only_small_covers_shown_large_are_worth_it() {
        // The model isn't installed in tests, so nothing is.
        assert!(!worth(120, 120, 400));
        assert!(!worth(600, 600, 400));
    }
}
