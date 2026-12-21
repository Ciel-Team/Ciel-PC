//! `ciel --shoot <folder>`: Ciel draws each page off screen, with what it really loads,
//! and saves it as a picture; then films a few moves as a GIF. Nothing shows on screen.

use std::{
    cell::Cell,
    collections::VecDeque,
    fs::{self, File},
    path::Path,
    rc::Rc,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use anyhow::{Result, anyhow};
use image::{
    Delay, Frame, RgbImage, RgbaImage,
    codecs::gif::{GifEncoder, Repeat},
    imageops::{self, FilterType},
};
use slint::{
    ComponentHandle, EventLoopError, Model, PhysicalSize, Rgb8Pixel,
    platform::{
        self, EventLoopProxy, Platform, WindowAdapter,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
};

use crate::{App, Music, Pages};

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 800;
/// The film's frames: 15 a second, at a little over half the size.
const STEP: Duration = Duration::from_millis(66);
const FILM_WIDTH: u32 = 720;

/// Every page, by the name its picture gets.
const PAGES: &[(&str, &str)] = &[
    ("01-home", "/"),
    ("02-explore", "/explore"),
    ("03-moods", "/moods"),
    ("04-search", "/search"),
    ("05-radio", "/radio"),
    ("06-library", "/library"),
    ("07-library-playlists", "/library/playlists"),
    ("08-library-albums", "/library/albums"),
    ("09-library-artists", "/library/artists"),
    ("10-library-songs", "/library/songs"),
    ("11-library-recent", "/library/recent"),
    ("12-library-downloads", "/library/downloads"),
    ("13-library-local", "/library/local"),
    ("14-replay", "/replay"),
    ("15-studio", "/studio"),
    ("16-listen-together", "/listen-together"),
    ("17-spotify", "/spotify"),
    ("18-settings-account", "/settings/account"),
    ("19-settings-appearance", "/settings/appearance"),
    ("20-settings-playback", "/settings/playback"),
    ("21-settings-sound", "/settings/sound"),
    ("22-settings-content", "/settings/content"),
    ("23-settings-connect", "/settings/connect"),
    ("24-settings-ai-models", "/settings/ai-models"),
    ("25-settings-desktop", "/settings/desktop"),
];

const DIALOGS: &[&str] = &["song-info", "pipeline", "addons", "lyrics", "support"];

type Job = Box<dyn FnOnce() + Send>;
type Jobs = Arc<Mutex<VecDeque<Job>>>;

struct Proxy(Jobs);

impl EventLoopProxy for Proxy {
    fn quit_event_loop(&self) -> Result<(), EventLoopError> {
        Ok(())
    }

    fn invoke_from_event_loop(&self, job: Job) -> Result<(), EventLoopError> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(job);
        Ok(())
    }
}

struct Headless {
    window: Rc<MinimalSoftwareWindow>,
    made: Cell<bool>,
    clock: Rc<Cell<Duration>>,
    jobs: Jobs,
}

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, platform::PlatformError> {
        // Only the main window is drawn; any other gets one of its own, never seen.
        if self.made.replace(true) {
            return Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer));
        }
        Ok(self.window.clone())
    }

    fn duration_since_start(&self) -> Duration {
        self.clock.get()
    }

    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        Some(Box::new(Proxy(self.jobs.clone())))
    }
}

/// Ciel's off-screen window, and the clock its animations run by.
pub struct Shooter {
    window: Rc<MinimalSoftwareWindow>,
    clock: Rc<Cell<Duration>>,
    jobs: Jobs,
    last: Cell<Instant>,
}

/// Puts Slint on the off-screen window; call before the app is made.
pub fn install() -> Result<Shooter> {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    let (clock, jobs): (Rc<Cell<Duration>>, Jobs) = Default::default();
    platform::set_platform(Box::new(Headless {
        window: window.clone(),
        made: Cell::new(false),
        clock: clock.clone(),
        jobs: jobs.clone(),
    }))
    .map_err(|problem| anyhow!("{problem}"))?;
    Ok(Shooter {
        window,
        clock,
        jobs,
        last: Cell::new(Instant::now()),
    })
}

impl Shooter {
    /// Moves the clock on by `by`, and runs what other threads sent back meanwhile.
    fn tick(&self, by: Duration) {
        self.clock.set(self.clock.get() + by);
        loop {
            let job = self
                .jobs
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front();
            match job {
                Some(job) => job(),
                None => break,
            }
        }
        platform::update_timers_and_animations();
    }

    /// Lets real time pass, so pages can load.
    fn wait(&self, seconds: f32) {
        let until = Instant::now() + Duration::from_secs_f32(seconds);
        while Instant::now() < until {
            std::thread::sleep(Duration::from_millis(16));
            let now = Instant::now();
            self.tick(now - self.last.replace(now));
        }
    }

    fn picture(&self) -> RgbImage {
        let (width, height) = (WIDTH as usize, HEIGHT as usize);
        let mut pixels = vec![Rgb8Pixel::default(); width * height];
        self.window.request_redraw();
        self.window.draw_if_needed(|renderer| {
            renderer.render(&mut pixels, width);
        });
        let bytes = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        RgbImage::from_raw(WIDTH, HEIGHT, bytes).unwrap_or_default()
    }

    fn save(&self, folder: &Path, name: &str) -> Result<()> {
        self.picture().save(folder.join(format!("{name}.png")))?;
        println!("shot {name}");
        Ok(())
    }

    /// `seconds` of film at the film's own pace, real time catching up between frames.
    fn film(&self, frames: &mut Vec<Frame>, seconds: f32) {
        let count = (seconds / STEP.as_secs_f32()).round() as usize;
        for _ in 0..count {
            self.tick(STEP);
            let small = imageops::resize(
                &self.picture(),
                FILM_WIDTH,
                FILM_WIDTH * HEIGHT / WIDTH,
                FilterType::Triangle,
            );
            let rgba = RgbaImage::from_fn(small.width(), small.height(), |x, y| {
                let [r, g, b] = small.get_pixel(x, y).0;
                image::Rgba([r, g, b, 255])
            });
            let delay = Delay::from_saturating_duration(STEP);
            frames.push(Frame::from_parts(rgba, 0, 0, delay));
        }
        self.last.set(Instant::now());
    }
}

/// Shoots every page and dialog into `folder`, then films `ux.gif`.
pub fn run(shooter: &Shooter, app: &App, folder: &Path) -> Result<()> {
    fs::create_dir_all(folder)?;
    app.window().set_size(PhysicalSize::new(WIDTH, HEIGHT));
    app.show()?;
    let pages = app.global::<Pages>();
    pages.set_dialog("".into());
    shooter.wait(10.0);
    for (name, page) in PAGES {
        pages.invoke_open((*page).into());
        shooter.wait(5.0);
        shooter.save(folder, name)?;
    }
    pages.invoke_open("/".into());
    shooter.wait(2.0);
    let music = app.global::<Music>();
    music.set_full(true);
    shooter.wait(2.0);
    shooter.save(folder, "30-full-player")?;
    for panel in ["lyrics", "up-next"] {
        music.set_full_panel(panel.into());
        shooter.wait(3.0);
        shooter.save(folder, &format!("31-full-player-{panel}"))?;
    }
    music.set_full_panel("".into());
    music.set_full(false);
    shooter.wait(1.0);
    for (at, dialog) in DIALOGS.iter().enumerate() {
        if *dialog == "song-info" {
            // As the song's menu does: Song Info is about the song the menu was opened on.
            let menus = app.global::<crate::Menus>();
            let item = music.get_now().item;
            menus.invoke_show_song("song".into(), item.clone(), 0, Default::default(), 0.0);
            menus.set_open("".into());
            app.global::<crate::Song>().invoke_load_info(item.id);
        }
        if *dialog == "pipeline" {
            // Nothing plays while shooting: a lossless file's words fill the stages in.
            let mut now = music.get_now();
            if !now.stream.contains(" · ") {
                now.stream = "FLAC · 44.1 kHz · 16-bit · Stereo · Local Storage".into();
                music.set_now(now);
            }
            app.global::<crate::Pipeline>().invoke_open();
        }
        pages.set_dialog((*dialog).into());
        shooter.wait(1.5);
        shooter.save(folder, &format!("{}-dialog-{dialog}", 40 + at))?;
        pages.set_dialog("".into());
        shooter.wait(0.5);
    }

    // Connect with a paired phone and its addons, and one found but not paired: none answer a shoot.
    let connect = app.global::<crate::Connect>();
    let addon = |name: &str, phone_only, added| crate::PhoneAddon {
        url: format!("https://{name}.example").into(),
        name: name.into(),
        phone_only,
        added,
    };
    let addons = vec![
        addon("Lyrics Plus", false, true),
        addon("Hi-Fi Source", false, false),
        addon("Equaliser", true, false),
    ];
    let phone = |name: &str, paired, addons: Vec<crate::PhoneAddon>| crate::ConnectDevice {
        id: name.into(),
        name: name.into(),
        paired,
        connected: true,
        song: if paired {
            "Tightrope".into()
        } else {
            "".into()
        },
        addons: slint::ModelRc::new(slint::VecModel::from(addons)),
    };
    let phones = vec![
        phone("Pixel 9", true, addons),
        phone("Galaxy S25", false, vec![]),
    ];
    connect.set_devices(slint::ModelRc::new(slint::VecModel::from(phones)));
    connect.set_paired_count(1);
    pages.invoke_open("/settings/connect".into());
    shooter.wait(2.0);
    shooter.save(folder, "70-connect-phones")?;
    pages.invoke_open("/".into());
    shooter.wait(1.0);

    // The update popup with release notes as GitHub writes them.
    let update = app.global::<crate::SoftwareUpdate>();
    update.set_version("3.1.0".into());
    update.set_has_installer(true);
    update.set_has_notes(true);
    let notes = "## What’s new\n- **Replay** stories with sound\n- A [quality badge](https://ciel.party) beside the song\n\n## Fixed\n- Phones show their *addons*";
    update.set_notes(crate::screens::release_notes(notes));
    pages.set_dialog("update".into());
    shooter.wait(1.5);
    shooter.save(folder, "71-update-notes")?;
    pages.set_dialog("".into());

    // Settings → Desktop's versions to go back to, as GitHub lists them.
    let row = |version: &str| crate::VersionRow {
        version: version.into(),
        older: true,
    };
    let rows = vec![row("2.0.5"), row("2.0.4"), row("2.0.3")];
    update.set_versions(slint::ModelRc::new(slint::VecModel::from(rows)));
    pages.invoke_open("/settings/desktop".into());
    shooter.wait(1.5);
    shooter.save(folder, "72-versions")?;
    update.set_older(true);
    update.set_version("2.0.5".into());
    update.set_has_notes(false);
    pages.set_dialog("update".into());
    shooter.wait(1.5);
    shooter.save(folder, "73-go-back")?;
    pages.set_dialog("".into());
    pages.invoke_open("/".into());

    // The Replay story, a page at a time, silent: a shoot plays nothing aloud.
    let story = app.global::<crate::Story>();
    story.invoke_open("intro".into());
    story.set_sound(false);
    shooter.wait(4.0);
    for at in 0..story.get_pages().row_count() {
        story.set_at(at as i32);
        story.set_progress(0.4);
        shooter.wait(2.0);
        let kind = story
            .get_pages()
            .row_data(at)
            .map(|p| p.kind)
            .unwrap_or_default();
        shooter.save(folder, &format!("6{at}-story-{kind}"))?;
    }
    story.invoke_share();
    shooter.wait(1.5);
    shooter.save(folder, "69-story-share")?;
    story.invoke_unshare();
    story.invoke_close();
    shooter.wait(0.5);

    let mut frames = Vec::new();
    for page in [
        "/",
        "/radio",
        "/library",
        "/replay",
        "/settings/appearance",
        "/",
    ] {
        pages.invoke_open(page.into());
        shooter.film(&mut frames, 1.2);
        shooter.wait(3.0);
        shooter.film(&mut frames, 0.8);
    }
    music.set_full(true);
    shooter.film(&mut frames, 1.5);
    music.set_full_panel("up-next".into());
    shooter.film(&mut frames, 1.5);
    music.set_full_panel("".into());
    music.set_full(false);
    shooter.film(&mut frames, 1.5);
    // The pipeline's pulse runs only while playing: shown as playing, though nothing sounds.
    let mut now = music.get_now();
    let was = now.playing;
    now.playing = true;
    music.set_now(now.clone());
    app.global::<crate::Pipeline>().invoke_open();
    pages.set_dialog("pipeline".into());
    shooter.film(&mut frames, 5.0);
    shooter.save(folder, "50-pipeline-pulse")?;
    pages.set_dialog("".into());
    now.playing = was;
    music.set_now(now.clone());
    // The player bar's artist, as if clicked.
    music.invoke_open_song_page(now.item.id.clone(), "artist".into());
    shooter.film(&mut frames, 1.0);
    shooter.wait(4.0);
    shooter.film(&mut frames, 1.5);
    shooter.save(folder, "51-artist-from-player-bar")?;
    let mut gif = GifEncoder::new_with_speed(File::create(folder.join("ux.gif"))?, 10);
    gif.set_repeat(Repeat::Infinite)?;
    gif.encode_frames(frames)?;
    println!("filmed ux.gif");
    Ok(())
}
