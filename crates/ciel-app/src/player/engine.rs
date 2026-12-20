//! What the player does with each order, and each time it looks at the song.

pub mod automix;
mod karaoke;
mod notes;
mod orders;
pub mod sound;
mod swap;

use std::{
    sync::{Arc, mpsc::Sender},
    time::{Duration, Instant},
};

use anyhow::{Error, Result};
use ciel_audio::{Song, Speaker};
use ciel_core::{
    player::{Move, Queue, Repeat, Resume, choose},
    youtube::{Library, State},
};

use super::{
    Clock, Now, Order, Shown,
    analyser::Analyser,
    loading::{Loaded, Loader},
    report::Reporter,
    settings::Settings,
};
use crate::online::Online;
use swap::Swap;

/// The next song is fetched this long before it is needed.
const EARLY: f64 = 10.0;
/// The least of a song that can still fade.
const SHORTEST_FADE: f64 = 1.0;
/// How long a song that won't play is shown before the next one starts.
const SKIP_AFTER: Duration = Duration::from_millis(1500);
/// Songs in a row that may fail before the player stops trying.
const MOST_FAILURES: u32 = 5;
const SAVE_EVERY: Duration = Duration::from_secs(5);
const ASK_AGAIN: Duration = Duration::from_secs(15);

/// The song after this one, on its way or ready.
struct Next {
    id: String,
    ticket: u64,
    /// A failure is explained when the song's turn comes.
    loaded: Option<Result<Loaded>>,
}

struct Front {
    song: Song,
    seconds: f64,
}

pub struct Engine {
    online: Online,
    loader: Loader,
    reporter: Reporter,
    show: Box<dyn Fn(Shown) + Send>,
    shown: Now,
    shown_queue: (Vec<u64>, usize),

    queue: Queue,
    settings: Settings,
    speaker: Option<Speaker>,
    speaker_tried: Option<Instant>,
    /// The song being heard, and the one being waited for.
    front: Option<Front>,
    waiting_for: Option<u64>,
    next: Option<Next>,
    swap: Option<Swap>,
    playing: bool,
    /// Where to start once the song has arrived.
    from: f64,
    /// Nobody picked this song, so it may be skipped if it won't play.
    by_itself: bool,
    /// The last song ended and nothing came after it.
    finished: bool,
    problem: Option<String>,
    skip_at: Option<Instant>,
    failures: u32,
    saved: Instant,
    asked: Instant,
    clock: Arc<Clock>,
    sound: sound::Sound,
    automix: automix::AutoMix,
    karaoke: karaoke::Karaoke,
}

impl Engine {
    pub fn new(
        online: Online,
        orders: Sender<Order>,
        show: Box<dyn Fn(Shown) + Send>,
        clock: Arc<Clock>,
        output: Arc<sound::Output>,
    ) -> Self {
        let store = online.store();
        let (settings, sound) = (
            Settings::read(&store.settings),
            sound::Sound::read(&store, output),
        );
        drop(store);
        let analyser = Analyser::new(online.clone(), orders.clone());
        Self {
            loader: Loader::new(online.clone(), orders.clone()),
            karaoke: karaoke::Karaoke::new(analyser.clone(), settings.karaoke_level),
            automix: automix::AutoMix::new(analyser),
            reporter: Reporter::new(online.clone(), orders),
            online,
            show,
            shown: Now::default(),
            shown_queue: Default::default(),
            queue: Queue::new(settings.shuffle, settings.repeat, settings.autoplay),
            settings,
            speaker: None,
            speaker_tried: None,
            front: None,
            waiting_for: None,
            next: None,
            swap: None,
            playing: false,
            from: 0.0,
            by_itself: false,
            finished: false,
            problem: None,
            skip_at: None,
            failures: 0,
            saved: Instant::now(),
            asked: Instant::now(),
            clock,
            sound,
        }
    }

    /// Finds where the listener left off. Signed in, that may be on another device.
    pub fn resume(&self) {
        let saved = Resume::read(&self.online.store().playback);
        let account = self.online.account();
        self.loader.ask(
            move |youtube| match youtube.is_signed_in() {
                true => Ok(youtube.library(Library::Recent)?.data.tracks),
                false => Ok(Vec::new()),
            },
            move |recent| {
                let latest = recent.unwrap_or_default().into_iter().next();
                Order::Resume(choose(latest, saved, &account))
            },
        );
    }

    /// Does what the queue decided.
    fn follow(&mut self, step: Move, fade: f64) {
        match step {
            Move::Load => self.load(0.0, fade),
            Move::Restart => {
                self.reporter.finish();
                self.playing = true;
                self.seek(0.0);
            }
            Move::Stay => {}
        }
    }

    /// Starts the queue's current song, at once if it is ready.
    fn load(&mut self, from: f64, fade: f64) {
        self.cancel_mix();
        let Some(id) = self.queue.current().map(|e| e.track.video_id.clone()) else {
            return;
        };
        self.reporter.finish();
        (self.playing, self.finished, self.from) = (true, false, from);
        (self.problem, self.skip_at) = (None, None);
        let next = self.next.take().filter(|next| next.id == id);
        if fade == 0.0 {
            self.front = None;
            self.speaker.iter().for_each(Speaker::stop);
        }
        match next {
            Some(Next {
                loaded: Some(loaded),
                ..
            }) => match loaded {
                Ok(loaded) => self.begin(loaded, fade),
                Err(problem) => self.failed(&problem),
            },
            Some(next) => self.waiting_for = Some(next.ticket),
            None => self.waiting_for = Some(self.loader.load(&id, from)),
        }
    }

    fn arrived(&mut self, ticket: u64, song: Result<Loaded>) {
        let mut song = Some(song);
        if self.mix_arrived(ticket, &mut song) {
            return;
        }
        let Some(song) = song else { return };
        if let Some(swap) = self.swap.take_if(|swap| swap.ticket == ticket) {
            self.swapped(swap, song);
        } else if self.waiting_for == Some(ticket) {
            match song {
                Ok(loaded) => self.begin(loaded, 0.0),
                Err(problem) => self.failed(&problem),
            }
        } else if let Some(next) = self.next.as_mut().filter(|next| next.ticket == ticket) {
            next.loaded = Some(song);
        }
    }

    fn begin(&mut self, mut loaded: Loaded, fade: f64) {
        self.waiting_for = None;
        if (self.from - loaded.song.position()).abs() > 0.5 {
            loaded.voice = loaded.song.seek(self.from);
        }
        self.open_speaker();
        let Loaded {
            song,
            voice,
            seconds,
        } = loaded;
        if let Some(speaker) = &self.speaker {
            match fade > 0.0 {
                true => speaker.fade_to(voice, fade),
                false => speaker.play(voice),
            }
            speaker.pause(!self.playing);
        }
        self.front = Some(Front { song, seconds });
        self.queue.started();
    }

    fn failed(&mut self, problem: &Error) {
        self.waiting_for = None;
        self.front = None;
        self.failures += 1;
        self.problem = Some(format!("{problem:#}"));
        let goes_on = self.by_itself && self.queue.has_next() && self.failures < MOST_FAILURES;
        self.playing = goes_on;
        self.skip_at = goes_on.then(|| Instant::now() + SKIP_AFTER);
    }

    fn advance(&mut self, ended: bool) {
        let fade = self.fade();
        self.by_itself = true;
        let step = self.queue.next(ended);
        if step == Move::Stay {
            (self.playing, self.finished) = (false, true);
            self.reporter.finish();
        }
        self.follow(step, if ended { fade } else { 0.0 });
    }

    /// How long a fade into the next song can be right now; 0 when there can't be one.
    fn fade(&self) -> f64 {
        let left = self.duration() - self.position();
        let fits = self.front.is_some() && left >= SHORTEST_FADE;
        if fits {
            self.crossfade().min(left)
        } else {
            0.0
        }
    }

    fn play_pause(&mut self) {
        self.playing = !self.playing;
        if self.skip_at.take().is_some() {
            return;
        }
        if self.playing && self.finished {
            self.finished = false;
            self.seek(0.0);
        } else if self.playing && self.front.is_none() && self.waiting_for.is_none() {
            self.failures = 0;
            self.load(self.from, 0.0);
        }
        if let Some(speaker) = &self.speaker {
            speaker.pause(!self.playing);
        }
        self.save();
    }

    fn seek(&mut self, seconds: f64) {
        self.cancel_mix();
        let seconds = match self.duration() {
            0.0 => seconds.max(0.0),
            duration => seconds.clamp(0.0, duration),
        };
        self.from = seconds;
        self.finished = false;
        if let Some(front) = &mut self.front {
            let voice = front.song.seek(seconds);
            if let Some(speaker) = &self.speaker {
                speaker.play(voice);
                speaker.pause(!self.playing);
            }
        }
    }

    /// Everything that happens by itself.
    pub fn look(&mut self) {
        if self.skip_at.is_some_and(|at| Instant::now() >= at) {
            self.advance(false);
        }
        self.open_speaker();
        self.follow_song();
        self.mix_ahead();
        self.sing_ahead();
        if let Some(entry) = self.queue.current() {
            let moving = self.playing && self.front.is_some() && self.waiting_for.is_none();
            self.clock
                .set(&entry.track.video_id, self.position(), moving);
        }
        self.prepare_next();
        if self.playing && self.saved.elapsed() >= SAVE_EVERY {
            self.save();
        }
        if self.asked.elapsed() >= ASK_AGAIN {
            self.asked = Instant::now();
            if !self.queue.has_next() {
                let wanted = self.queue.wants_radio(true);
                self.ask_radio(wanted);
            }
        }
        self.tell();
    }

    fn follow_song(&mut self) {
        let Some(front) = &self.front else { return };
        let position = front.song.position();
        if let Some(entry) = self.queue.current() {
            let state = match self.playing {
                true => State::Playing,
                false => State::Paused,
            };
            self.reporter.look(&entry.track.video_id, position, state);
        }
        if !self.playing {
            return;
        }
        if position > SHORTEST_FADE {
            self.failures = 0;
        }
        if let Some(problem) = front.song.problem().filter(|_| front.song.ended()) {
            (self.from, self.by_itself) = (position, false);
            self.failed(&Error::msg(problem));
        } else if !self.automix.holds() && (front.song.ended() || self.can_fade()) {
            self.advance(true);
        }
    }

    fn can_fade(&self) -> bool {
        let crossfade = self.crossfade();
        let ready = self
            .next
            .as_ref()
            .is_some_and(|next| matches!(next.loaded, Some(Ok(_))));
        ready
            && crossfade > 0.0
            && self.queue.repeat() != Repeat::One
            && self.fade() > 0.0
            && self.duration() - self.position() <= crossfade
    }

    /// Fetches the next song shortly before its turn.
    fn prepare_next(&mut self) {
        let left = self.duration() - self.position();
        if self.front.is_none() || left > EARLY + self.crossfade() {
            return;
        }
        let Some(id) = self.queue.upcoming().map(|track| track.video_id.clone()) else {
            return;
        };
        if self.next.as_ref().is_none_or(|next| next.id != id) {
            self.next = Some(Next {
                ticket: self.loader.load(&id, 0.0),
                id,
                loaded: None,
            });
        }
    }

    fn position(&self) -> f64 {
        let front = self.front.as_ref();
        let offset = self.heard_offset();
        let heard = front.map_or(self.from, |front| front.song.position() - offset);
        self.mix_position().unwrap_or(heard)
    }

    fn duration(&self) -> f64 {
        let known = self.queue.current().and_then(|e| e.track.duration_sec);
        let front = self.front.as_ref().map(|front| front.seconds);
        front.filter(|s| *s > 0.0).or(known).unwrap_or(0.0)
    }

    pub fn close(mut self) {
        self.save();
        self.reporter.close();
    }
}
