//! Plays a short clip round and round where a still cover would be.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::Result;
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer, Weak};

use super::{apple::Spot, video::Clip};
use crate::{App, Look, Moving, Music, Pages, ReplayCards};

type Pixels = SharedPixelBuffer<Rgba8Pixel>;

/// How often to look whether a clip that is out of sight has come back.
const GLANCE: Duration = Duration::from_millis(200);
/// Narrower than this, an artist's clip stands in the middle of the page with soft sides.
const WIDE: f64 = 1.35;
/// How much of each side is soft.
const SOFT: f64 = 0.18;

/// What the player's thread and the window tell each other.
struct Stage<'a> {
    window: &'a Weak<App>,
    spot: Spot,
    on: &'a Arc<AtomicBool>,
    seen: Arc<AtomicBool>,
}

impl Spot {
    /// shortcut: a cover scrolled off the top of its page keeps playing; pause it too if that
    /// shows in the battery.
    fn in_sight(self, app: &App) -> bool {
        let music = app.global::<Music>();
        let full = music.get_full();
        let shown = match self {
            Self::Song => full && music.get_now().playing,
            Self::Album | Self::Artist => !full,
            Self::Cards => !full && app.global::<Pages>().get_page() == "/library",
            Self::Welcome => !app.global::<Look>().get_welcomed(),
        };
        shown && !app.window().is_minimized() && !app.global::<Look>().get_still()
    }

    pub(super) fn show(self, app: &App, picture: Image) {
        let view = app.global::<Moving>();
        match self {
            Self::Song => view.set_song(picture),
            Self::Album | Self::Artist => view.set_page(picture),
            Self::Cards => app.global::<ReplayCards>().set_motion(picture),
            Self::Welcome => view.set_welcome(picture),
        }
    }
}

impl Stage<'_> {
    /// Hands the window a picture, and learns whether anyone can see it.
    fn give(&self, pixels: Option<Pixels>) {
        let (spot, on, seen) = (self.spot, self.on.clone(), self.seen.clone());
        let _ = self.window.upgrade_in_event_loop(move |app| {
            seen.store(spot.in_sight(&app), Relaxed);
            if let Some(pixels) = pixels.filter(|_| on.load(Relaxed)) {
                spot.show(&app, Image::from_rgba8(pixels));
            }
        });
    }
}

/// Plays until `on` is turned off.
pub(super) fn play(
    window: &Weak<App>,
    spot: Spot,
    clip: &[u8],
    on: &Arc<AtomicBool>,
) -> Result<()> {
    let mut clip = Clip::of(clip)?;
    let stage = Stage {
        window,
        spot,
        on,
        seen: Arc::new(AtomicBool::new(true)),
    };
    while on.load(Relaxed) {
        clip.video.seek(0.0)?;
        let (mut start, mut shown) = (Instant::now(), false);
        while let Some(mut frame) = clip.video.read(start.elapsed().as_secs_f64())? {
            shown = true;
            let at = Duration::from_secs_f64(frame.at.max(0.0));
            thread::sleep(at.saturating_sub(start.elapsed()));
            if spot == Spot::Artist {
                soften(&mut frame.pixels, frame.width, frame.height);
            }
            stage.give(Some(Pixels::clone_from_slice(
                &frame.pixels,
                frame.width,
                frame.height,
            )));
            while on.load(Relaxed) && !stage.seen.load(Relaxed) {
                thread::sleep(GLANCE);
                start += GLANCE;
                stage.give(None);
            }
            if !on.load(Relaxed) {
                return Ok(());
            }
        }
        // No picture at all: don't go round as fast as the computer can.
        if !shown {
            thread::sleep(GLANCE);
        }
    }
    Ok(())
}

fn soften(pixels: &mut [u8], width: u32, height: u32) {
    if f64::from(width) / f64::from(height) >= WIDE {
        return;
    }
    let (wide, soft) = (width as usize, f64::from(width) * SOFT);
    for row in pixels.chunks_exact_mut(wide * 4) {
        for at in 0..soft as usize {
            let alpha = (at as f64 / soft * 255.0) as u8;
            row[at * 4 + 3] = alpha;
            row[(wide - 1 - at) * 4 + 3] = alpha;
        }
    }
}

/// Starts the ink clip at `spot` the first time it is asked for; it rests while out of
/// sight. The welcome and the Replay cards share it.
#[cfg(any(windows, target_os = "macos"))]
pub(super) fn play_once(screen: &super::Screen, spot: Spot) {
    use std::sync::Mutex;

    static STARTED: Mutex<Vec<Spot>> = Mutex::new(Vec::new());
    let mut started = STARTED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if started.contains(&spot) {
        return;
    }
    started.push(spot);
    let window = screen.window.clone();
    thread::spawn(move || {
        // shortcut: 7.5 MB inside the program; fetch it with the AI models if size matters.
        let clip = include_bytes!("../../assets/motion/ink.mp4");
        let on = Arc::new(AtomicBool::new(true));
        if let Err(problem) = play(&window, spot, clip, &on) {
            eprintln!("{spot:?} clip: {problem:#}");
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_a_narrow_clip_gets_soft_sides() {
        let mut square = vec![255; 100 * 100 * 4];
        super::soften(&mut square, 100, 100);
        let alpha = [0, 9, 50, 90, 99].map(|x| square[(100 + x) * 4 + 3]);
        assert_eq!(alpha, [0, 127, 255, 127, 0]);
        let mut wide = vec![255; 160 * 90 * 4];
        super::soften(&mut wide, 160, 90);
        assert!(wide.iter().all(|part| *part == 255));
    }
}
