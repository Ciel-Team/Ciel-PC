//! Icons scaled down with care, and Windows icon files holding every size Windows asks for:
//! given only a large picture, Windows shrinks it roughly and small icons come out ragged.
//! build.rs includes this file too.

use image::{DynamicImage, RgbaImage, imageops};

#[cfg(any(windows, test))]
const SIZES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];

/// `art` at `size` square. Colour is weighted by opacity while scaling, so clear pixels
/// don't grey the edges, and small sizes are sharpened a touch.
pub fn scaled(art: &DynamicImage, size: u32) -> RgbaImage {
    if (art.width(), art.height()) == (size, size) {
        return art.to_rgba8();
    }
    let mut weighted = art.to_rgba32f();
    for pixel in weighted.pixels_mut() {
        let [r, g, b, a] = pixel.0;
        pixel.0 = [r * a, g * a, b * a, a];
    }
    let mut small = imageops::resize(&weighted, size, size, imageops::FilterType::Lanczos3);
    for pixel in small.pixels_mut() {
        let [r, g, b, a] = pixel.0;
        let a = a.clamp(0.0, 1.0);
        let colour = |c: f32| {
            if a > 0.001 {
                (c / a).clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        pixel.0 = [colour(r), colour(g), colour(b), a];
    }
    let small = DynamicImage::ImageRgba32F(small).into_rgba8();
    if size <= 64 {
        imageops::unsharpen(&small, 0.5, 1)
    } else {
        small
    }
}

#[cfg(any(windows, test))]
pub fn ico(art: &DynamicImage) -> image::ImageResult<Vec<u8>> {
    use image::{
        ExtendedColorType,
        codecs::ico::{IcoEncoder, IcoFrame},
    };
    let frames = SIZES
        .iter()
        .map(|&size| IcoFrame::as_png(&scaled(art, size), size, size, ExtendedColorType::Rgba8))
        .collect::<image::ImageResult<Vec<_>>>()?;
    let mut file = Vec::new();
    IcoEncoder::new(&mut file).encode_images(&frames)?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_icon_holds_every_size() {
        let made = ico(&DynamicImage::new_rgba8(256, 256)).unwrap();
        assert_eq!(usize::from(made[4]), SIZES.len());
    }

    #[test]
    fn clear_pixels_do_not_grey_the_edges() {
        // White on the left, nothing on the right: what shows must stay white.
        let art = RgbaImage::from_fn(64, 64, |x, _| {
            image::Rgba(if x < 30 { [255; 4] } else { [0; 4] })
        });
        let small = scaled(&art.into(), 16);
        assert!(small.pixels().all(|p| p.0[3] <= 8 || p.0[0] >= 250));
    }
}
