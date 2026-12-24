//! Decides what the speakers play: the current song, a fade into the next, and the
//! volume.

use std::{
    f32::consts::FRAC_PI_2,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc::{Receiver, TryRecvError},
    },
};

use crate::{
    Frame, RATE,
    automix::{Deck, Mix},
    karaoke::{Singing, VocalCut},
    lab::{Lab, Settings},
    spectrum::Meter,
    stretch::Tune,
};

/// How fast the volume follows a change, so it never clicks: about 5 ms.
const GLIDE: f32 = 1.0 / (0.005 * RATE as f32);
const SILENT: f32 = 0.0001;

/// Sound on its way from a song to the speakers.
pub struct Voice {
    pub(crate) frames: Receiver<Frame>,
    pub(crate) heard: Arc<Heard>,
    /// Where in its song it starts, in frames. Karaoke uses this to find its masks.
    pub(crate) start: u64,
}

/// What has become of a voice.
#[derive(Default)]
pub(crate) struct Heard {
    pub frames: AtomicU64,
    pub ended: AtomicBool,
    /// The speakers want sound that has not arrived yet.
    pub waiting: AtomicBool,
}

impl Voice {
    pub(crate) fn next(&mut self) -> Frame {
        let frame = self.frames.try_recv();
        let waiting = frame == Err(TryRecvError::Empty);
        if self.heard.waiting.load(Relaxed) != waiting {
            self.heard.waiting.store(waiting, Relaxed);
        }
        match frame {
            Ok(frame) => {
                self.heard.frames.fetch_add(1, Relaxed);
                frame
            }
            Err(TryRecvError::Disconnected) => {
                self.heard.ended.store(true, Relaxed);
                [0.0; 2]
            }
            Err(TryRecvError::Empty) => [0.0; 2],
        }
    }
}

pub(crate) enum Order {
    /// Switch immediately, ending any fade.
    Play(Voice),
    /// Over this many seconds.
    Fade(Voice, f32),
    /// Starts the moment the current song ends; `None` cancels that.
    Then(Option<Voice>),
    Stop,
    Pause(bool),
    Volume(f32),
    Lab(Box<Settings>),
    /// Karaoke on, or off.
    Sing(Option<Singing>),
    /// An AutoMix mix from the song in front into the next.
    Mix(Box<Mix>),
}

/// What is playing: a song, or a song still on a deck after a mix.
pub(crate) enum Source {
    Voice(Voice),
    Deck(Box<Deck>),
    Silent,
}

impl Source {
    pub fn next(&mut self) -> Frame {
        match self {
            Self::Voice(voice) => voice.next(),
            Self::Deck(deck) => deck.next_frame(),
            Self::Silent => [0.0; 2],
        }
    }

    /// Its song has nothing more to give.
    pub fn ran_out(&self) -> bool {
        match self {
            Self::Voice(voice) => voice.heard.ended.load(Relaxed),
            Self::Deck(deck) => deck.ran_out(),
            Self::Silent => false,
        }
    }

    /// Frames of its song played so far.
    pub fn heard(&self) -> u64 {
        match self {
            Self::Voice(voice) => voice.heard.frames.load(Relaxed),
            Self::Deck(deck) => deck.heard(),
            Self::Silent => 0,
        }
    }
}

struct Leaving {
    voice: Source,
    done: u32,
    length: u32,
}

pub(crate) struct Mixer {
    orders: Receiver<Order>,
    front: Option<Source>,
    leaving: Option<Leaving>,
    mix: Option<Box<Mix>>,
    paused: bool,
    volume: f32,
    level: f32,
    lab: Option<Box<Lab>>,
    sing: Option<Box<VocalCut>>,
    tune: Option<Box<Tune>>,
    meter: Meter,
    then: Option<Voice>,
}

impl Mixer {
    pub fn new(orders: Receiver<Order>) -> Self {
        Self {
            orders,
            front: None,
            leaving: None,
            mix: None,
            paused: false,
            volume: 1.0,
            level: 0.0,
            lab: None,
            sing: None,
            tune: None,
            meter: Meter::default(),
            then: None,
        }
    }

    pub fn fill(&mut self, out: &mut [f32]) {
        while let Ok(order) = self.orders.try_recv() {
            self.obey(order);
        }
        let pairs = out.as_chunks_mut().0;
        match self.tune.take() {
            Some(mut tune) => {
                tune.fill(pairs, || self.next());
                self.tune = Some(tune);
            }
            None => pairs.iter_mut().for_each(|pair| *pair = self.next()),
        }
        if let Some(lab) = &mut self.lab {
            lab.run(pairs);
        }
        self.meter.hear(pairs);
        for sample in pairs.as_flattened_mut() {
            *sample = soft_clip(*sample);
        }
    }

    fn obey(&mut self, order: Order) {
        match order {
            Order::Play(voice) => {
                self.front = Some(Source::Voice(voice));
                (self.leaving, self.mix, self.then) = (None, None, None);
            }
            Order::Fade(voice, seconds) => {
                let length = (seconds * RATE as f32) as u32;
                (self.mix, self.then) = (None, None);
                self.leaving = self
                    .front
                    .replace(Source::Voice(voice))
                    .map(|voice| Leaving {
                        voice,
                        done: 0,
                        length: length.max(1),
                    });
            }
            Order::Mix(mix) => (self.mix, self.then) = (Some(mix), None),
            Order::Then(voice) => self.then = voice,
            Order::Sing(singing) => self.sing = singing.map(|s| Box::new(VocalCut::new(s))),
            Order::Stop => {
                (self.front, self.leaving, self.mix, self.then) = (None, None, None, None);
            }
            Order::Pause(paused) => self.paused = paused,
            Order::Volume(volume) => self.volume = volume.clamp(0.0, 1.0),
            Order::Lab(settings) => {
                Tune::set(&mut self.tune, &settings);
                match &mut self.lab {
                    Some(lab) => lab.set(*settings),
                    None => self.lab = Some(Box::new(Lab::new(*settings))),
                }
            }
        }
    }

    fn next(&mut self) -> Frame {
        let goal = if self.paused { 0.0 } else { self.volume };
        self.level += (goal - self.level) * GLIDE;
        if self.paused && self.level < SILENT {
            return [0.0; 2];
        }
        // Where the current song is, for Karaoke. A deck's position is not known.
        let at = match &self.front {
            Some(Source::Voice(voice)) => Some(voice.start + voice.heard.frames.load(Relaxed)),
            _ => None,
        };
        let mut frame = match &mut self.mix {
            Some(mix) => {
                let frame = mix.next(&mut self.front);
                if mix.over() {
                    self.mix = None;
                }
                frame
            }
            None => match &mut self.front {
                Some(front) => {
                    let frame = front.next();
                    match self.then.take_if(|_| front.ran_out()) {
                        Some(then) => {
                            *front = Source::Voice(then);
                            front.next()
                        }
                        None => frame,
                    }
                }
                None => return [0.0; 2],
            },
        };
        if let Some(leaving) = &mut self.leaving {
            let old = leaving.voice.next();
            // Equal power: the two together stay at the same loudness all the way
            // through.
            let angle = leaving.done as f32 / leaving.length as f32 * FRAC_PI_2;
            let (rising, falling) = angle.sin_cos();
            frame = [0, 1].map(|side| frame[side] * rising + old[side] * falling);
            leaving.done += 1;
            if leaving.done >= leaving.length {
                self.leaving = None;
            }
        }
        if let Some(cut) = &mut self.sing {
            frame = cut.run(frame, at);
        }
        frame.map(|sample| sample * self.level)
    }
}

/// Leaves sound below 0.9 alone and smoothly rounds off louder peaks to stay under 1.0,
/// so loud songs and EQ boosts do not clip harshly.
fn soft_clip(sample: f32) -> f32 {
    const KNEE: f32 = 0.9;
    let size = sample.abs();
    if size <= KNEE {
        return sample;
    }
    (KNEE + (1.0 - KNEE) * ((size - KNEE) / (1.0 - KNEE)).tanh()).copysign(sample)
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Sender, channel};

    use super::*;

    #[test]
    fn loud_peaks_bend_under_full_scale() {
        assert_eq!(soft_clip(0.5), 0.5);
        assert_eq!(soft_clip(-0.9), -0.9);
        let bent = soft_clip(1.01);
        assert!(bent > 0.95 && bent < 1.0, "{bent}");
        assert!(soft_clip(-4.0) >= -1.0 && soft_clip(f32::MAX) <= 1.0);
        assert!(soft_clip(0.95) < soft_clip(1.0));
    }

    fn mixer() -> (Sender<Order>, Mixer) {
        let (orders, receive) = channel();
        let mut mixer = Mixer::new(receive);
        mixer.level = 1.0;
        (orders, mixer)
    }

    fn voice(value: f32, frames: usize) -> (Voice, Arc<Heard>) {
        let (send, receive) = channel();
        (0..frames).for_each(|_| send.send([value; 2]).unwrap());
        let heard = Arc::new(Heard::default());
        let voice = Voice {
            frames: receive,
            heard: heard.clone(),
            start: 0,
        };
        (voice, heard)
    }

    fn hear(mixer: &mut Mixer, frames: usize) -> Vec<f32> {
        let mut out = vec![9.0; frames * 2];
        mixer.fill(&mut out);
        out.into_iter().step_by(2).collect()
    }

    #[test]
    fn counts_what_was_heard_and_notices_the_end() {
        let (orders, mut mixer) = mixer();
        let (voice, heard) = voice(0.5, 100);
        orders.send(Order::Play(voice)).unwrap();
        assert_eq!(hear(&mut mixer, 100), vec![0.5; 100]);
        assert!(!heard.ended.load(Relaxed));
        assert_eq!(hear(&mut mixer, 1), [0.0]);
        assert!(heard.ended.load(Relaxed));
        assert_eq!(heard.frames.load(Relaxed), 100);
    }

    #[test]
    fn speed_takes_more_of_the_song_for_the_same_time() {
        let (orders, mut mixer) = mixer();
        let (voice, heard) = voice(0.5, RATE as usize);
        orders.send(Order::Play(voice)).unwrap();
        hear(&mut mixer, 100);
        assert_eq!(heard.frames.load(Relaxed), 100);
        let faster = Settings {
            speed: 1.5,
            ..Settings::default()
        };
        orders.send(Order::Lab(Box::new(faster))).unwrap();
        hear(&mut mixer, 1001);
        hear(&mut mixer, 1001);
        assert_eq!(heard.frames.load(Relaxed), 100 + 3003);
    }

    #[test]
    fn the_next_song_follows_with_nothing_between() {
        let (orders, mut mixer) = mixer();
        let ((first, _), (second, heard)) = (voice(0.5, 100), voice(0.25, 100));
        orders.send(Order::Play(first)).unwrap();
        orders.send(Order::Then(Some(second))).unwrap();
        let out = hear(&mut mixer, 150);
        assert_eq!(out[..100], [0.5; 100]);
        assert_eq!(out[100..], [0.25; 50]);
        assert_eq!(heard.frames.load(Relaxed), 50);
    }

    #[test]
    fn a_fade_stays_level_and_lets_the_old_song_go() {
        let (orders, mut mixer) = mixer();
        let ((old, gone), (new, _)) = (voice(0.5, RATE as usize), voice(0.5, RATE as usize));
        orders.send(Order::Play(old)).unwrap();
        hear(&mut mixer, 10);
        orders.send(Order::Fade(new, 0.5)).unwrap();
        let heard = hear(&mut mixer, RATE as usize / 2);
        // Two different songs add up as power, so equal ones peak at 1.41 times in the
        // middle.
        assert!((heard[heard.len() / 2] - 0.5 * 2.0_f32.sqrt()).abs() < 0.001);
        assert!((heard[0] - 0.5).abs() < 0.001);
        assert!(mixer.leaving.is_none());
        assert_eq!(Arc::strong_count(&gone), 1);
    }

    #[test]
    fn pausing_goes_quiet_without_a_click_and_without_losing_sound() {
        let (orders, mut mixer) = mixer();
        let (voice, heard) = voice(1.0, RATE as usize);
        orders.send(Order::Play(voice)).unwrap();
        orders.send(Order::Pause(true)).unwrap();
        let quiet = hear(&mut mixer, RATE as usize / 2);
        let steps = quiet.windows(2).map(|w| (w[0] - w[1]).abs());
        assert!(steps.fold(0.0, f32::max) < 0.01);
        assert_eq!(*quiet.last().unwrap(), 0.0);
        let at = heard.frames.load(Relaxed);
        hear(&mut mixer, 1000);
        assert_eq!(heard.frames.load(Relaxed), at);
    }
}
