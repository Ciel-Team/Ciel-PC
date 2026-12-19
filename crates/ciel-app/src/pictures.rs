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

use anyhow::Result;
use ciel_core::pictures::{self, Pictures};
use slint::{ComponentHandle, Image, Rgb8Pixel, SharedPixelBuffer, Weak};

use crate::App;

/// How many load at the same time.
const AT_ONCE: usize = 6;
/// How much may be kept before old ones go: 128 MB.
const ROOM: usize = 128 << 20;

type Pixels = SharedPixelBuffer<Rgb8Pixel>;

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
                _ => find(&wanted, pictures::sized(&address, pixels), now),
            }
        });
}

fn find(wanted: &Sender<String>, address: String, now: i32) -> Image {
    ALBUM.with_borrow_mut(|album| {
        album.seen.insert(address.clone(), now);
        if let Some((picture, _)) = album.pictures.get(&address) {
            return picture.clone().unwrap_or_default();
        }
        album.pictures.insert(address.clone(), (None, 0));
        let _ = wanted.send(address);
        Image::default()
    })
}

fn fetch(wanted: &Mutex<Receiver<String>>, window: &Weak<App>) {
    let source = Pictures::default();
    loop {
        let next = wanted.lock().unwrap_or_else(PoisonError::into_inner).recv();
        let Ok(address) = next else { return };
        let pixels = open(&source, &address).ok();
        let _ = window.upgrade_in_event_loop(move |app| arrived(&app, address, pixels));
    }
}

fn open(source: &Pictures, address: &str) -> Result<Pixels> {
    let picture = image::load_from_memory(&source.load(address)?)?.into_rgb8();
    let (width, height) = picture.dimensions();
    Ok(Pixels::clone_from_slice(picture.as_raw(), width, height))
}

fn arrived(app: &App, address: String, pixels: Option<Pixels>) {
    let pictures = app.global::<crate::Pictures>();
    let (now, came) = (pictures.get_loaded(), pixels.is_some());
    ALBUM.with_borrow_mut(|album| album.keep(address, pixels, now));
    // Not after a failure, or a missing picture would be asked for without end.
    pictures.set_loaded(now + i32::from(came));
}

impl Album {
    /// A picture that didn't load is forgotten, so it is tried again when another arrives.
    fn keep(&mut self, address: String, pixels: Option<Pixels>, now: i32) {
        let Some(pixels) = pixels else {
            self.forget(&address);
            return;
        };
        let size = pixels.as_bytes().len();
        self.size += size;
        self.pictures
            .insert(address, (Some(Image::from_rgb8(pixels)), size));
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
    fn forgets_what_was_out_of_sight_longest() {
        let mut album = Album::default();
        let quarter = || Some(Pixels::new(4096, (ROOM / 4 / 4096 / 3) as u32 + 1));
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
