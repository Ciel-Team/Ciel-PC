//! Joins the queue, the downloads and the speakers. It runs on a thread of its own, so
//! the window never waits for the internet and the music never waits for the window.

mod analyser;
mod engine;
mod loading;
pub(crate) use loading::{Loaded, open_now};
pub mod local;
mod report;
mod settings;
#[cfg(test)]
mod tests;

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use ciel_core::{
    model::{Radio, Track},
    player::{Entry, Move, Queue, Repeat, Resume, Wanted},
    youtube::{Play, Version},
};
use engine::Engine;
pub use engine::{
    automix::{Overview, Side},
    sleep::{SleepFor, countdown, sleep_length},
    sound::{read_exclusive, read_lab},
};

use crate::online::Online;

/// How often the player looks at the song.
const LOOK: Duration = Duration::from_millis(50);

type Edit = Box<dyn FnOnce(&mut Queue, f64) -> Move + Send>;

enum Order {
    Edit(Edit),
    StartRadio(Track),
    /// The song with this id, for its other version.
    Swap(String, Version),
    PlayPause,
    /// Playing or paused, whichever it is now.
    Playing(bool),
    Seek(f64),
    Volume(f64),
    Mute,
    Crossfade(f64),
    AutoMix(bool),
    /// The longest blend, in bars.
    AutoMixBars(f64),
    /// What the Automix overview shows.
    Overview(Box<dyn FnOnce(Option<Overview>) + Send>),
    Karaoke(bool),
    Sleep(SleepFor),
    SleepFadeOut(bool),
    SleepMinutes(u32),
    KaraokeLevel(f64),
    /// The song whose lyrics are timed word by word, for Karaoke.
    Singable(Option<String>),
    /// An AutoMix analysis finished.
    Analysed,
    LoopPrepared((String, String), Option<Box<engine::automix::Prepared>>),
    Lab(Box<ciel_audio::lab::Settings>),
    Exclusive(bool),
    /// Somebody signed in or out.
    AccountChanged,
    Close,
    /// What the helpers found, away from this thread.
    Loaded(u64, Result<Loaded>),
    AutoPlay(Wanted, Result<Radio>),
    Radio(Track, Result<Radio>),
    PlayOpened(String, Option<Play>),
    Resume(Option<Resume>),
}

/// What the window shows, sent whenever it changes.
pub enum Shown {
    Now(Box<Now>),
    Queue(Vec<Entry>, usize),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Now {
    pub track: Option<Track>,
    pub playing: bool,
    /// Waiting for the internet.
    pub loading: bool,
    /// Whole seconds, so the window isn't redrawn more than it must.
    pub position: u32,
    pub duration: u32,
    pub volume: f64,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub autoplay: bool,
    pub crossfade: f64,
    pub automix: bool,
    pub automix_bars: f64,
    /// The stretch of the song the next AutoMix mix covers, in its seconds.
    pub mix_window: Option<(f64, f64)>,
    /// Two songs are heard at once.
    pub mixing: bool,
    /// How the coming mix goes: blend, filter, crossfade or loop.
    pub mix_style: Option<String>,
    pub karaoke: bool,
    /// Seconds until the sleep timer pauses, while one of minutes runs.
    pub sleep_left: Option<u32>,
    pub sleep_after_song: bool,
    pub sleep_fade_out: bool,
    pub sleep_minutes: u32,
    pub karaoke_level: f64,
    /// "", "preparing", "singing" or "failed".
    pub karaoke_status: &'static str,
    pub radio: bool,
    /// Why the song won't play.
    pub problem: Option<String>,
    /// Stats for Nerds: what is heard, such as "opus · 48 kHz · 160 kbps".
    pub stream: String,
}

/// Where the song is, finer than [`Now`] tells it, for a music video to follow.
#[derive(Default)]
pub struct Clock(Mutex<Option<(String, f64, Instant, bool)>>);

impl Clock {
    fn set(&self, id: &str, seconds: f64, playing: bool) {
        let mut clock = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        *clock = Some((id.to_owned(), seconds, Instant::now(), playing));
    }

    /// The song heard now, the second of it, and whether it is moving.
    pub fn now(&self) -> Option<(String, f64, bool)> {
        let clock = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (id, seconds, at, playing) = clock.as_ref()?;
        // Counted on between the player's looks, so the video moves smoothly.
        let moved = if *playing {
            at.elapsed().as_secs_f64()
        } else {
            0.0
        };
        Some((id.clone(), seconds + moved, *playing))
    }
}

/// The buttons. Every one returns at once.
pub struct Player {
    orders: Sender<Order>,
    pub clock: Arc<Clock>,
    /// What the settings say about the way sound goes out.
    pub output: Arc<engine::sound::Output>,
    thread: Mutex<Option<JoinHandle<()>>>,
    /// Told after each button that changes what plays, so a party hears of it.
    intent: Mutex<Option<Box<dyn Fn() + Send>>>,
    /// Set while the party itself moves the player.
    quiet: AtomicBool,
}

impl Player {
    pub fn start(online: Online, show: impl Fn(Shown) + Send + 'static) -> Result<Self> {
        let (orders, receive) = channel();
        let (sender, clock) = (orders.clone(), Arc::new(Clock::default()));
        let output = Arc::new(engine::sound::Output::default());
        let said = output.clone();
        let ticks = clock.clone();
        let thread = thread::Builder::new()
            .name("player".into())
            .spawn(move || {
                let engine = Engine::new(online, sender, Box::new(show), ticks, said);
                run(engine, &receive);
            })
            .context("the player didn’t start")?;
        Ok(Self {
            orders,
            thread: Mutex::new(Some(thread)),
            intent: Mutex::default(),
            quiet: AtomicBool::new(false),
            clock,
            output,
        })
    }

    /// Any change to the queue; the second value is the second being heard.
    pub fn edit(&self, edit: impl FnOnce(&mut Queue, f64) -> Move + Send + 'static) {
        self.order(Order::Edit(Box::new(edit)));
        self.intent();
    }

    pub fn start_radio(&self, track: Track) {
        self.order(Order::StartRadio(track));
        self.intent();
    }

    pub fn swap(&self, id: String, version: Version) {
        self.order(Order::Swap(id, version));
        self.intent();
    }

    pub fn play_pause(&self) {
        self.order(Order::PlayPause);
        self.intent();
    }

    pub fn seek(&self, seconds: f64) {
        self.order(Order::Seek(seconds));
        self.intent();
    }

    pub fn set_playing(&self, on: bool) {
        self.order(Order::Playing(on));
        self.intent();
    }

    pub fn set_volume(&self, volume: f64) {
        self.order(Order::Volume(volume));
    }

    pub fn mute(&self) {
        self.order(Order::Mute);
    }

    pub fn set_sleep(&self, wanted: SleepFor) {
        self.order(Order::Sleep(wanted));
    }

    pub fn set_sleep_fade_out(&self, on: bool) {
        self.order(Order::SleepFadeOut(on));
    }

    pub fn set_sleep_minutes(&self, minutes: u32) {
        self.order(Order::SleepMinutes(minutes));
    }

    pub fn set_karaoke(&self, on: bool) {
        self.order(Order::Karaoke(on));
    }

    pub fn set_karaoke_level(&self, level: f64) {
        self.order(Order::KaraokeLevel(level));
    }

    pub fn set_singable(&self, id: Option<String>) {
        self.order(Order::Singable(id));
    }

    pub fn set_automix(&self, on: bool) {
        self.order(Order::AutoMix(on));
    }

    pub fn set_automix_bars(&self, bars: f64) {
        self.order(Order::AutoMixBars(bars));
    }

    /// Answers on the player's own thread.
    pub fn overview(&self, show: impl FnOnce(Option<Overview>) + Send + 'static) {
        self.order(Order::Overview(Box::new(show)));
    }

    pub fn set_crossfade(&self, seconds: f64) {
        self.order(Order::Crossfade(seconds));
    }

    pub fn set_lab(&self, settings: ciel_audio::lab::Settings) {
        self.order(Order::Lab(Box::new(settings)));
    }

    pub fn set_exclusive(&self, on: bool) {
        self.order(Order::Exclusive(on));
    }

    pub fn account_changed(&self) {
        self.order(Order::AccountChanged);
    }

    /// Stops the music and waits until the place in the song is saved.
    pub fn close(&self) {
        self.order(Order::Close);
        let thread = self.thread.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(thread) = { thread }.take() {
            let _ = thread.join();
        }
    }

    pub fn on_intent(&self, told: impl Fn() + Send + 'static) {
        *self.intent.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(told));
    }

    /// Moves the player without telling the party, since the party asked for it.
    pub fn quietly<R>(&self, act: impl FnOnce(&Self) -> R) -> R {
        self.quiet.store(true, Relaxed);
        let done = act(self);
        self.quiet.store(false, Relaxed);
        done
    }

    fn intent(&self) {
        if self.quiet.load(Relaxed) {
            return;
        }
        if let Some(told) = &*self.intent.lock().unwrap_or_else(PoisonError::into_inner) {
            told();
        }
    }

    fn order(&self, order: Order) {
        let _ = self.orders.send(order);
    }
}

fn run(mut engine: Engine, orders: &Receiver<Order>) {
    engine.resume();
    loop {
        match orders.recv_timeout(LOOK) {
            Ok(Order::Close) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(order) => engine.obey(order),
            Err(RecvTimeoutError::Timeout) => {}
        }
        engine.look();
    }
    engine.close();
}
