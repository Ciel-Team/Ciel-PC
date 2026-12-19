//! Phase 0 trial: can Slint look and move like today's Ciel?
//!
//!     cargo run --release -p trial-look                 use it: scroll, play, click the player bar
//!     cargo run --release -p trial-look -- player       starts with the full-screen player open
//!     cargo run --release -p trial-look -- measure      times its own frames for a few seconds

slint::include_modules!();

use std::{cell::RefCell, rc::Rc, time::Duration, time::Instant};

use anyhow::Result;
use slint::{Image, ModelRc, Rgb8Pixel, SharedPixelBuffer, Timer};

const COVERS: [&[u8]; 6] = [
    include_bytes!("../assets/album-0.jpg"),
    include_bytes!("../assets/album-1.jpg"),
    include_bytes!("../assets/album-2.jpg"),
    include_bytes!("../assets/album-3.jpg"),
    include_bytes!("../assets/album-4.jpg"),
    include_bytes!("../assets/album-5.jpg"),
];

fn main() -> Result<()> {
    let mode = std::env::args().nth(1).unwrap_or_default();
    slint::BackendSelector::new()
        .renderer_name("skia".into())
        .select()?;
    let app = App::new()?;
    let backdrops = COVERS
        .into_iter()
        .map(backdrop)
        .collect::<Result<Vec<_>>>()?;
    app.set_backdrops(ModelRc::from(backdrops.as_slice()));
    let thumbs = COVERS.into_iter().map(thumb).collect::<Result<Vec<_>>>()?;
    app.set_thumbs(ModelRc::from(thumbs.as_slice()));
    app.set_expanded(mode == "player");
    if mode == "measure" {
        measure(&app);
    }
    Ok(app.run()?)
}

/// The cover as the full-screen player's background, blurred once and kept, matching
/// today's `blur(36px) saturate(1.35) brightness(0.9)`.
fn backdrop(cover: &[u8]) -> Result<Image> {
    // A quarter of the size is plenty for something this soft, and far quicker.
    let small = image::load_from_memory(cover)?
        .thumbnail(136, 136)
        .to_rgb8();
    let mut soft = image::imageops::blur(&small, 3.4);
    for pixel in soft.pixels_mut() {
        let [r, g, b] = pixel.0.map(f32::from);
        let grey = 0.213 * r + 0.715 * g + 0.072 * b;
        pixel.0 = [r, g, b].map(|c| ((grey + (c - grey) * 1.35) * 0.9) as u8);
    }
    Ok(picture(&soft))
}

/// Twice the 40 px a row shows, for screens at 200%.
fn thumb(cover: &[u8]) -> Result<Image> {
    Ok(picture(
        &image::load_from_memory(cover)?.thumbnail(80, 80).to_rgb8(),
    ))
}

fn picture(pixels: &image::RgbImage) -> Image {
    let (width, height) = pixels.dimensions();
    Image::from_rgb8(SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(
        pixels, width, height,
    ))
}

/// Home for 5 seconds, then the player opening and closing, with every frame timed.
fn measure(app: &App) {
    let frames = Rc::new(RefCell::new(Vec::<Instant>::new()));
    let seen = frames.clone();
    app.on_ticked(move || seen.borrow_mut().push(Instant::now()));
    app.set_measuring(true);

    let after = |seconds: f32, then: Box<dyn FnOnce(App)>| {
        let app = app.as_weak();
        Timer::single_shot(Duration::from_secs_f32(seconds), move || {
            if let Some(app) = app.upgrade() {
                then(app);
            }
        });
    };
    let report = move |name: &'static str, frames: &Rc<RefCell<Vec<Instant>>>| {
        let mut gaps: Vec<f32> = frames
            .borrow()
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).as_secs_f32() * 1000.0)
            .collect();
        frames.borrow_mut().clear();
        gaps.sort_by(f32::total_cmp);
        let Some(worst) = gaps.last() else {
            return println!("{name}: nothing was drawn");
        };
        let average = gaps.iter().sum::<f32>() / gaps.len() as f32;
        let slow = gaps.iter().filter(|gap| **gap > 17.5).count();
        println!(
            "{name}: {:.0} frames a second, slowest {worst:.1} ms, {slow} of {} over 17.5 ms",
            1000.0 / average,
            gaps.len()
        );
    };
    let (home, moving) = (frames.clone(), frames.clone());
    after(
        1.0,
        Box::new({
            let frames = frames.clone();
            move |_| frames.borrow_mut().clear()
        }),
    );
    after(
        6.0,
        Box::new(move |app| {
            report("Home", &home);
            app.set_expanded(true);
        }),
    );
    after(6.7, Box::new(|app| app.set_expanded(false)));
    after(7.4, Box::new(|app| app.set_expanded(true)));
    after(8.1, Box::new(|app| app.set_expanded(false)));
    after(
        8.7,
        Box::new(move |_| {
            report("Opening and closing the player", &moving);
            let _ = slint::quit_event_loop();
        }),
    );
}
