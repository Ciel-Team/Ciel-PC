//! The music video in the full-screen player, in step with the sound.
//!
//! YouTube's video comes split into fragments, which Windows' own decoder won't read, so it is
//! saved, laid out as one plain MP4, and decoded from the file.

use std::{
    cell::RefCell,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    },
    thread,
    time::Duration,
};

use anyhow::Result;
use ciel_core::youtube::{Refusal, VIDEO_HEIGHT};
use ciel_platform::{
    remux,
    video::{Frame, Video},
};
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};

use super::Screen;
use crate::Music;

/// How far ahead of the sound the picture may be before it jumps back.
const DRIFT: f64 = 1.0;
/// How far behind it may be before it jumps ahead. Nearer, reading on is quicker, since a jump
/// lands up to five seconds early: on a slow computer it would jump again before catching up.
const BEHIND: f64 = 10.0;
/// How the files clips play from are named.
const NAME: &str = "ciel-video-";
const NAP: Duration = Duration::from_millis(10);
/// The height chosen in the full player; a change loads the video again.
static HEIGHT: AtomicU32 = AtomicU32::new(VIDEO_HEIGHT);
/// Where the choice is kept.
const KEPT: &str = "videoHeight";

/// Clears away clips left behind when Ciel was closed or stopped while they played.
fn tidy() -> Option<()> {
    // Not this run's own: the welcome's clip may already be open.
    let own = format!("{NAME}{}-", std::process::id());
    for file in std::fs::read_dir(std::env::temp_dir()).ok()?.flatten() {
        let name = file.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(NAME) && name.ends_with(".mp4") && !name.starts_with(&own) {
            // Windows keeps the ones another copy of Ciel still plays.
            let _ = std::fs::remove_file(file.path());
        }
    }
    Some(())
}

pub fn join(screen: &Screen) {
    thread::spawn(tidy);
    let app = screen.window.unwrap();
    let kept = screen
        .online
        .store()
        .settings
        .get(KEPT)
        .and_then(|v| v.as_u64());
    HEIGHT.store(kept.map_or(VIDEO_HEIGHT, |h| h as u32), Relaxed);
    let music = app.global::<Music>();
    music.set_video_height(HEIGHT.load(Relaxed) as i32);
    let (online, window) = (screen.online.clone(), screen.window.clone());
    music.on_set_video_height(move |height| {
        HEIGHT.store(height.max(0) as u32, Relaxed);
        online.keep(KEPT, height.into());
        if let Some(app) = window.upgrade() {
            app.global::<Music>().set_video_height(height);
        }
    });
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

/// A video and the file it plays from, which goes when the video does.
pub(super) struct Clip {
    // First, since Windows won't delete a file that is still open.
    pub video: Video,
    _file: Scrap,
}

struct Scrap(PathBuf);

impl Drop for Scrap {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

impl Scrap {
    fn new() -> Self {
        // A name of its own, since the last video may still be open.
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let (copy, number) = (std::process::id(), NEXT.fetch_add(1, Relaxed));
        Self(std::env::temp_dir().join(format!("{NAME}{copy}-{number}.mp4")))
    }
}

impl Clip {
    /// Opens an MP4, laid out plainly first if it is in fragments.
    pub fn of(mp4: &[u8]) -> Result<Self> {
        let file = Scrap::new();
        match remux::unfragment(mp4) {
            Ok(plain) => std::fs::write(&file.0, plain)?,
            Err(_) => std::fs::write(&file.0, mp4)?,
        }
        let video = Video::open(&file.0.to_string_lossy())?;
        Ok(Self { video, _file: file })
    }
}

fn load(screen: &Screen, id: &str, height: u32) -> Result<Clip> {
    let file = Scrap::new();
    let youtube = screen.online.youtube()?;
    let heights: Vec<i32> = youtube
        .video_heights(id)
        .into_iter()
        .map(|h| h as i32)
        .collect();
    let _ = screen.window.upgrade_in_event_loop(move |app| {
        let heights = slint::ModelRc::new(slint::VecModel::from(heights));
        app.global::<Music>().set_video_heights(heights);
    });
    youtube.save_video(id, height, &file.0)?;
    Clip::of(&std::fs::read(&file.0)?)
}

/// Follows the song: a new video when it changes, a jump when it is seeked, still when paused.
fn watch(screen: &Screen, running: &AtomicBool) {
    let clock = screen.player.clock.clone();
    let mut playing: Option<(String, Option<Clip>)> = None;
    let mut loaded = HEIGHT.load(Relaxed);
    let mut next: Option<Frame> = None;
    while running.load(Relaxed) {
        thread::sleep(NAP);
        let Some((id, seconds, _)) = clock.now() else {
            continue;
        };
        let height = HEIGHT.load(Relaxed);
        if playing.as_ref().is_none_or(|(shown, _)| *shown != id) || height != loaded {
            tell(screen, "loading");
            next = None;
            drop(playing.take());
            loaded = height;
            let clip = load(screen, &id, height);
            // Turned off, or off and on again, while it loaded: no longer this one's to tell.
            if !running.load(Relaxed) {
                return;
            }
            tell(
                screen,
                match &clip {
                    Ok(_) => "",
                    Err(problem) if problem.is::<Refusal>() => "missing",
                    Err(problem) => {
                        eprintln!("video {id}: {problem:#}");
                        "failed"
                    }
                },
            );
            playing = Some((id, clip.ok()));
            continue;
        }
        let Some((_, Some(Clip { video, .. }))) = playing.as_mut() else {
            continue;
        };
        let gap = next.as_ref().map(|frame| frame.at - seconds);
        if gap.is_none_or(|gap| !(-BEHIND..=DRIFT).contains(&gap)) {
            let _ = video.seek(seconds);
            next = video.read(seconds).ok().flatten();
            // At once, even while paused.
            if let Some(frame) = &next {
                show(screen, frame);
            }
        }
        if let Some(frame) = next.take_if(|frame| frame.at <= seconds) {
            // Late pictures are passed over.
            next = video.read(seconds).ok().flatten();
            if seconds - frame.at < DRIFT {
                show(screen, &frame);
            }
        }
    }
}
