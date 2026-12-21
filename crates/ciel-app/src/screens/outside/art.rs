//! The small pictures Windows shows for Ciel.

use ciel_platform::shell::{Picture, screen, taskbar::Face};
use slint::{ComponentHandle, Image};

use crate::{App, Music, Outside};

/// The Ciel icons to choose from; the first is the usual one. Each comes at 256 pixels and
/// in three tray sizes.
macro_rules! brands {
    ($($name:literal),*) => {
        [$((
            $name,
            [
                include_bytes!(concat!("../../../assets/brand/", $name, ".png")).as_slice(),
                include_bytes!(concat!("../../../assets/brand/tray-", $name, ".png")),
                include_bytes!(concat!("../../../assets/brand/tray-", $name, "@2x.png")),
                include_bytes!(concat!("../../../assets/brand/tray-", $name, "@3x.png")),
            ],
        )),*]
    };
}

const BRANDS: [(&str, [&[u8]; 4]); 7] = brands!(
    "snow",
    "ciel",
    "festive",
    "black-on-white-rounded",
    "white-on-black-rounded",
    "black-transparent",
    "white-transparent"
);

/// The saved choice, or the usual one if it isn't a choice any more.
pub fn brand(saved: &str) -> &'static str {
    // Sky was Ciel's name before.
    let saved = if saved == "sky" { "ciel" } else { saved };
    let known = BRANDS.iter().find(|(name, _)| *name == saved);
    known.unwrap_or(&BRANDS[0]).0
}

pub fn tray(chosen: &str) -> Picture {
    let sizes = BRANDS.iter().find(|(name, _)| *name == chosen);
    let (_, sizes) = sizes.unwrap_or(&BRANDS[0]);
    let size = (screen::screen(None).scale.ceil() as usize).clamp(1, 3);
    let picture = image::load_from_memory(sizes[size]).map(image::DynamicImage::into_rgba8);
    let picture = picture.unwrap_or_default();
    Picture {
        width: picture.width() as i32,
        rgba: picture.into_raw(),
    }
}

/// The chosen icon as an .ico for the shortcuts: one 256-pixel picture, kept as the PNG it is.
pub fn ico(chosen: &str) -> Vec<u8> {
    let sizes = BRANDS.iter().find(|(name, _)| *name == chosen);
    let png = sizes.unwrap_or(&BRANDS[0]).1[0];
    // One picture; its entry: 256 by 256 (written 0), 32 bits, its length, and where it starts.
    let mut ico = vec![0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 1, 0, 32, 0];
    ico.extend((png.len() as u32).to_le_bytes());
    ico.extend(22u32.to_le_bytes());
    ico.extend(png);
    ico
}

const SIZE: u32 = 32;
/// Every picture the taskbar's buttons need, and whether it is of something turned off.
const BUTTONS: [(&str, bool); 9] = [
    (include_str!("../../../assets/icons/shuffle.svg"), true),
    (include_str!("../../../assets/icons/shuffle.svg"), false),
    (include_str!("../../../assets/icons/previous.svg"), false),
    (include_str!("../../../assets/icons/play.svg"), false),
    (include_str!("../../../assets/icons/pause.svg"), false),
    (include_str!("../../../assets/icons/next.svg"), false),
    (include_str!("../../../assets/icons/repeat.svg"), true),
    (include_str!("../../../assets/icons/repeat.svg"), false),
    (include_str!("../../../assets/icons/repeat-one.svg"), false),
];

pub fn buttons(light: bool) -> Vec<Picture> {
    let shade = if light { 24 } else { 255 };
    BUTTONS
        .iter()
        .map(|(svg, off)| draw(svg, shade, *off))
        .collect()
}

fn draw(svg: &str, shade: u8, off: bool) -> Picture {
    let sized = format!("<svg width=\"{SIZE}\" height=\"{SIZE}\" ");
    let svg = svg.replacen("<svg ", &sized, 1);
    let drawn = Image::load_from_svg_data(svg.as_bytes()).ok();
    let pixels = drawn
        .and_then(|image| image.to_rgba8())
        .unwrap_or_else(|| slint::SharedPixelBuffer::new(0, 0));
    let strength = if off { 0.52 } else { 1.0 };
    Picture {
        width: pixels.width() as i32,
        rgba: pixels
            .as_slice()
            .iter()
            .flat_map(|p| [shade, shade, shade, (f32::from(p.a) * strength) as u8])
            .collect(),
    }
}

/// How the buttons are now.
pub fn faces(app: &App) -> [Face; 5] {
    let music = app.global::<Music>();
    let now = music.get_now();
    let some = !now.item.id.is_empty();
    let face = |picture, tip, enabled| Face {
        picture,
        tip,
        enabled,
    };
    [
        match now.shuffle {
            true => face(1, "Shuffle: On", true),
            false => face(0, "Shuffle: Off", true),
        },
        face(2, "Previous", some),
        match now.playing {
            true => face(4, "Pause", some),
            false => face(3, "Play", some),
        },
        face(5, "Next", app.global::<Outside>().get_has_next()),
        match now.repeat.as_str() {
            "one" => face(8, "Repeat: One", true),
            "all" => face(7, "Repeat: All", true),
            _ => face(6, "Repeat: Off", true),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_is_there() {
        for (name, _) in BRANDS {
            let picture = tray(brand(name));
            assert!(picture.rgba.iter().any(|part| *part > 0), "{name}");
        }
        assert_eq!(brand("sepia"), "snow");
        assert_eq!(brand("sky"), "ciel");
        let ico = ico("ciel");
        assert_eq!(&ico[22..26], b"\x89PNG");
        let length = u32::from_le_bytes(ico[14..18].try_into().unwrap());
        assert_eq!(ico.len() - 22, length as usize);
        for (at, picture) in buttons(false).into_iter().enumerate() {
            assert_eq!(picture.width, 32, "{at}");
            assert!(
                picture.rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 100),
                "{at}"
            );
        }
    }
}
