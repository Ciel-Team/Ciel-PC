//! Loads the pictures on screen and forgets the ones that have been out of sight longest.

use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
};

use anyhow::{Context, Result};
use ciel_core::pictures::{self, Pictures};
use slint::{Color, ComponentHandle, Image, Rgb8Pixel, Rgba8Pixel, SharedPixelBuffer, Weak};

use crate::App;

/// How many load at the same time.
const AT_ONCE: usize = 6;
/// How much may be kept before old ones go: 128 MB.
const ROOM: usize = 128 << 20;

enum Pixels {
    Solid(SharedPixelBuffer<Rgb8Pixel>),
    /// An artist's lettering has nothing behind it.
    Clear(SharedPixelBuffer<Rgba8Pixel>),
}

impl Pixels {
    /// The picture and how much memory it takes.
    fn finish(self) -> (Image, usize) {
        match self {
            Self::Solid(pixels) => {
                let size = pixels.as_bytes().len();
                (Image::from_rgb8(pixels), size)
            }
            Self::Clear(pixels) => {
                let size = pixels.as_bytes().len();
                (Image::from_rgba8(pixels), size)
            }
        }
    }
}

#[derive(Default)]
struct Album {
    /// `None` while it loads.
    pictures: HashMap<String, (Option<Image>, usize)>,
    /// When each was last asked for, counted in arrivals.
    seen: HashMap<String, i32>,
    size: usize,
}

thread_local! {
    /// Only the window's thread may hold pictures it draws.
    static ALBUM: RefCell<Album> = RefCell::default();
}

pub fn join(app: &App) {
    let (wanted, receive) = channel();
    let receive = Arc::new(Mutex::new(receive));
    for _ in 0..AT_ONCE {
        let (receive, window) = (receive.clone(), app.as_weak());
        thread::spawn(move || fetch(&receive, &window));
    }
    let window = app.as_weak();
    app.global::<crate::Pictures>()
        .on_find(move |address, width, now| {
            let scale = window.upgrade().map_or(1.0, |a| a.window().scale_factor());
            let pixels = (width * scale).ceil() as u32;
            match pixels {
                0 => Image::default(),
                _ if address.is_empty() => Image::default(),
                _ => find(&wanted, pictures::sized(&address, pixels), pixels, now),
            }
        });
}

fn find(wanted: &Sender<(String, u32)>, address: String, pixels: u32, now: i32) -> Image {
    ALBUM.with_borrow_mut(|album| {
        album.seen.insert(address.clone(), now);
        if let Some((picture, _)) = album.pictures.get(&address) {
            return picture.clone().unwrap_or_default();
        }
        album.pictures.insert(address.clone(), (None, 0));
        let _ = wanted.send((address, pixels));
        Image::default()
    })
}

fn fetch(wanted: &Mutex<Receiver<(String, u32)>>, window: &Weak<App>) {
    let source = Pictures::default();
    loop {
        let next = wanted.lock().unwrap_or_else(PoisonError::into_inner).recv();
        let Ok((address, wanted)) = next else { return };
        let pixels = open(&source, &address, wanted).ok();
        let _ = window.upgrade_in_event_loop(move |app| arrived(&app, address, pixels));
    }
}

fn open(source: &Pictures, address: &str, wanted: u32) -> Result<Pixels> {
    let (wash, address) = Wash::of(address);
    // A song file's own cover, for downloads and Local Music.
    let bytes = match address.strip_prefix("cover:") {
        Some(path) => {
            ciel_audio::cover(std::path::Path::new(path))?.context("the file has no cover")?
        }
        None => source.load(address)?,
    };
    let picture = image::load_from_memory(&bytes)?;
    if picture.color().has_alpha() && wash.is_none() {
        let picture = picture.into_rgba8();
        let (width, height) = picture.dimensions();
        let pixels = SharedPixelBuffer::clone_from_slice(picture.as_raw(), width, height);
        return Ok(Pixels::Clear(pixels));
    }
    let mut picture = picture.into_rgb8();
    let (width, height) = picture.dimensions();
    if crate::sharpen::worth(width, height, wanted) {
        match crate::sharpen::sharpen(&picture) {
            Ok(sharp) => picture = sharp,
            Err(problem) => eprintln!("sharpening: {problem:#}"),
        }
    }
    if let Some((wash, tint)) = wash {
        picture
            .pixels_mut()
            .for_each(|p| p.0 = wash.apply(p.0, tint));
    }
    let (width, height) = picture.dimensions();
    let pixels = SharedPixelBuffer::clone_from_slice(picture.as_raw(), width, height);
    Ok(Pixels::Solid(pixels))
}

/// How a mood or genre tile colours the cover it borrows. Written in front of the cover's
/// address, so each colouring is kept as a picture of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wash {
    /// From a shade of the tile's colour to a light one.
    Duotone,
    /// Greys darkening the tile's colour.
    Multiply,
}

impl Wash {
    pub fn address(self, cover: &str, tint: Color) -> String {
        let (r, g, b) = (tint.red(), tint.green(), tint.blue());
        format!("{self:?} {r} {g} {b} {cover}")
    }

    fn of(address: &str) -> (Option<(Self, [u8; 3])>, &str) {
        let parts: Vec<&str> = address.splitn(5, ' ').collect();
        let [wash, r, g, b, cover] = parts[..] else {
            return (None, address);
        };
        let wash = match wash {
            "Duotone" => Self::Duotone,
            _ => Self::Multiply,
        };
        let tint = [r, g, b].map(|part| part.parse().unwrap_or_default());
        (Some((wash, tint)), cover)
    }

    fn apply(self, [r, g, b]: [u8; 3], tint: [u8; 3]) -> [u8; 3] {
        let grey = (0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b)) / 255.0;
        tint.map(|part| {
            let part = f32::from(part);
            let (low, high) = match self {
                Self::Duotone => (part * 0.32, part * 0.68 + 255.0 * 0.32),
                Self::Multiply => (part * 0.25, part),
            };
            (low + (high - low) * grey).round() as u8
        })
    }
}

fn arrived(app: &App, address: String, pixels: Option<Pixels>) {
    let pictures = app.global::<crate::Pictures>();
    let (now, came) = (pictures.get_loaded(), pixels.is_some());
    ALBUM.with_borrow_mut(|album| album.keep(address, pixels, now));
    // Not after a failure, or a missing picture would be asked for without end.
    pictures.set_loaded(now + i32::from(came));
    if came {
        crate::screens::follow(app);
    }
}

impl Album {
    /// A picture that didn't load is forgotten, so it is tried again when another arrives.
    fn keep(&mut self, address: String, pixels: Option<Pixels>, now: i32) {
        let Some(pixels) = pixels else {
            self.forget(&address);
            return;
        };
        let (picture, size) = pixels.finish();
        self.size += size;
        self.pictures.insert(address, (Some(picture), size));
        if self.size > ROOM {
            let old: Vec<String> = self.out_of_sight(now);
            for address in old {
                if self.size <= ROOM {
                    break;
                }
                self.forget(&address);
            }
        }
    }

    /// Everything on screen asks again at each arrival; the rest, oldest first.
    fn out_of_sight(&self, now: i32) -> Vec<String> {
        let mut old: Vec<_> = self.seen.iter().filter(|(_, at)| **at < now).collect();
        old.sort_by_key(|(_, at)| **at);
        old.into_iter()
            .map(|(address, _)| address.clone())
            .collect()
    }

    fn forget(&mut self, address: &str) {
        self.seen.remove(address);
        if let Some((_, size)) = self.pictures.remove(address) {
            self.size -= size;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_borrowed_cover_takes_the_tiles_colour() {
        let cover = "https://lh3.googleusercontent.com/a=w60";
        let address = Wash::Duotone.address(cover, Color::from_rgb_u8(100, 0, 200));
        let (wash, bare) = Wash::of(&address);
        assert_eq!((wash, bare), (Some((Wash::Duotone, [100, 0, 200])), cover));
        assert!(pictures::sized(&address, 200).ends_with("=w226-h226-l90-rj"));
        assert_eq!(Wash::of(cover), (None, cover));
        assert_eq!(Wash::Duotone.apply([0; 3], [100, 0, 200]), [32, 0, 64]);
        assert_eq!(Wash::Multiply.apply([255; 3], [100, 0, 200]), [100, 0, 200]);
    }

    #[test]
    fn forgets_what_was_out_of_sight_longest() {
        let mut album = Album::default();
        let quarter = || {
            Some(Pixels::Solid(SharedPixelBuffer::new(
                4096,
                (ROOM / 4 / 4096 / 3) as u32 + 1,
            )))
        };
        for (now, name) in ["a", "b", "c", "d"].into_iter().enumerate() {
            album.seen.insert(name.into(), now as i32);
            album.keep(name.into(), quarter(), now as i32);
        }
        assert!(!album.pictures.contains_key("a"));
        assert_eq!(album.pictures.len(), 3);

        // Everything in sight stays, even when it is too much.
        for at in album.seen.values_mut() {
            *at = 9;
        }
        album.keep("e".into(), quarter(), 9);
        assert_eq!(album.pictures.len(), 4);
    }
}
