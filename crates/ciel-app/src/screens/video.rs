//! The music video in the full-screen player, in step with the sound.
//!
//! YouTube's video comes split into fragments, which Windows' own decoder won't read, so it is
//! saved, laid out as one plain MP4, and decoded from the file.

use std::{
    cell::RefCell,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread,
    time::Duration,
};

use anyhow::Result;
use ciel_platform::{
    remux,
    video::{Frame, Video},
};
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};

use super::Screen;
use crate::Music;

/// How far apart the picture and the sound may drift before the picture jumps.
const DRIFT: f64 = 1.0;
const NAP: Duration = Duration::from_millis(10);

pub fn join(screen: &Screen) {
    let app = screen.window.unwrap();
    // The watcher running now; turning the video off or on again stops it.
    let running: RefCell<Arc<AtomicBool>> = RefCell::default();
    let screen = screen.clone();
    app.global::<Music>().on_toggle_video(move || {
        let app = screen.window.unwrap();
        let music = app.global::<Music>();
        let on = !music.get_show_video();
        music.set_show_video(on);
        running.borrow().store(false, Relaxed);
        if on {
            let flag = Arc::new(AtomicBool::new(true));
            *running.borrow_mut() = flag.clone();
            let screen = screen.clone();
            let _ = thread::Builder::new()
                .name("video".into())
                .spawn(move || watch(&screen, &flag));
        }
    });
}

fn tell(screen: &Screen, state: &'static str) {
    let _ = screen.window.upgrade_in_event_loop(move |app| {
        let music = app.global::<Music>();
        music.set_video_state(state.into());
        if !state.is_empty() {
            music.set_video(Image::default());
        }
    });
}

fn show(screen: &Screen, frame: &Frame) {
    let pixels =
        SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&frame.pixels, frame.width, frame.height);
    let _ = screen.window.upgrade_in_event_loop(move |app| {
        app.global::<Music>().set_video(Image::from_rgba8(pixels));
    });
}

fn load(screen: &Screen, id: &str) -> Result<Video> {
    let file: PathBuf = std::env::temp_dir().join("ciel-video.mp4");
    screen.online.youtube()?.save_video(id, &file)?;
    std::fs::write(&file, remux::unfragment(&std::fs::read(&file)?)?)?;
    Video::open(&file.to_string_lossy())
}

/// Follows the song: a new video when it changes, a jump when it is seeked, still when paused.
fn watch(screen: &Screen, running: &AtomicBool) {
    let clock = screen.player.clock.clone();
    let mut playing: Option<(String, Option<Video>)> = None;
    let mut next: Option<Frame> = None;
    while running.load(Relaxed) {
        thread::sleep(NAP);
        let Some((id, seconds, _)) = clock.now() else {
            continue;
        };
        if playing.as_ref().is_none_or(|(shown, _)| *shown != id) {
            tell(screen, "loading");
            next = None;
            let video = load(screen, &id).ok();
            tell(screen, if video.is_some() { "" } else { "missing" });
            playing = Some((id, video));
            continue;
        }
        let Some((_, Some(video))) = playing.as_mut() else {
            continue;
        };
        if next
            .as_ref()
            .is_none_or(|frame| (frame.at - seconds).abs() > DRIFT)
        {
            let _ = video.seek(seconds);
            next = video.read().ok().flatten();
        }
        // Late pictures are passed over; the one due now is shown.
        while let Some(frame) = next.take_if(|frame| frame.at <= seconds) {
            next = video.read().ok().flatten();
            if next.as_ref().is_none_or(|later| later.at > seconds) {
                show(screen, &frame);
            }
        }
    }
}
