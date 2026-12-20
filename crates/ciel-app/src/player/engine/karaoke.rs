//! Karaoke while it's on: Ciel Desktop's `playback/karaoke/session.ts`. The song's sound
//! is fetched and decoded on its own, as AutoMix's analysis does, and its masks worked
//! out a model window at a time just ahead of what's heard; from the last 40 s, the
//! next song's first ones, so it starts already cut. Only a song with lyrics timed word
//! by word is cut, and AutoMix and crossfades wait while it's on.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, PoisonError},
    thread,
};

use anyhow::Result;
use ciel_audio::{
    analysis::{resample::resample, vocal_mask},
    karaoke::{LATENCY, MODEL_RATE, STEP_SEC, Singing, WINDOW_SAMPLES, Window, needed_windows},
};

use super::Engine;
use crate::player::analyser::Analyser;

const NEXT_FROM_END_SEC: f64 = 40.0;

/// One song's sound at the model's rate, and the masks worked out from it.
#[derive(Default)]
struct Audio {
    samples: Option<Arc<[Vec<f32>; 2]>>,
    loading: bool,
    failed: bool,
    windows: HashMap<usize, Arc<Window>>,
    asked: HashSet<usize>,
}

type Songs = Arc<Mutex<HashMap<String, Audio>>>;

pub struct Karaoke {
    analyser: Analyser,
    pub on: bool,
    /// The song whose lyrics are timed word by word: the only one cut.
    pub singable: Option<String>,
    singing: Singing,
    songs: Songs,
    /// The speaker has the cut: false again when a new one opens.
    pub sent: bool,
    /// "", "preparing", "singing" or "failed".
    pub status: &'static str,
}

impl Karaoke {
    pub fn new(analyser: Analyser, level: f64) -> Self {
        let singing = Singing::new(level as f32);
        Self {
            analyser,
            on: false,
            singable: None,
            singing,
            songs: Songs::default(),
            sent: false,
            status: "",
        }
    }

    /// How far the cut holds the sound back.
    pub fn latency(&self) -> f64 {
        if self.on {
            LATENCY as f64 / f64::from(ciel_audio::RATE)
        } else {
            0.0
        }
    }

    fn song<T>(&self, id: &str, read: impl FnOnce(&mut Audio) -> T) -> T {
        read(
            self.songs
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(id.to_owned())
                .or_default(),
        )
    }

    /// Asks for window `index` of song `id`, once its sound is in.
    fn ask(&self, id: &str, index: usize) {
        let samples = self.song(id, |audio| {
            if audio.samples.is_none() && !audio.loading && !audio.failed {
                audio.loading = true;
                self.load(id);
            }
            (!audio.asked.contains(&index))
                .then(|| audio.samples.clone())
                .flatten()
                .inspect(|_| {
                    audio.asked.insert(index);
                })
        });
        let Some(samples) = samples else { return };
        let (songs, masks, id) = (
            self.songs.clone(),
            self.singing.masks.clone(),
            id.to_owned(),
        );
        thread::spawn(move || {
            let from = (index as f64 * STEP_SEC * MODEL_RATE).round() as usize;
            let slice = |side: &Vec<f32>| {
                side[from.min(side.len())..(from + WINDOW_SAMPLES).min(side.len())].to_vec()
            };
            let (left, right) = (slice(&samples[0]), slice(&samples[1]));
            let mask = (!left.is_empty())
                .then(|| vocal_mask(&left, &right))
                .flatten();
            let mut songs = songs.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(audio) = songs.get_mut(&id) else {
                return;
            };
            let Some((values, frames)) = mask else {
                audio.failed = !left.is_empty();
                return;
            };
            let window = Arc::new(Window {
                start: index as f64 * STEP_SEC,
                values,
                frames,
            });
            audio.windows.insert(index, window.clone());
            let mut masks = masks.lock().unwrap_or_else(PoisonError::into_inner);
            if masks.id == id {
                masks.add(index, window);
            }
        });
    }

    fn load(&self, id: &str) {
        let (songs, analyser, id) = (self.songs.clone(), self.analyser.clone(), id.to_owned());
        thread::spawn(move || {
            let read = || -> Result<[Vec<f32>; 2]> {
                let bytes = analyser
                    .bytes(&id)
                    .map(Ok)
                    .unwrap_or_else(|| analyser.fetch(&id).map(Arc::new))?;
                let frames = ciel_audio::decode_all(std::io::Cursor::new(bytes.to_vec()))?;
                let side = |c: usize| {
                    resample(
                        &frames.iter().map(|f| f[c]).collect::<Vec<_>>(),
                        f64::from(ciel_audio::RATE),
                        MODEL_RATE,
                    )
                };
                Ok([side(0), side(1)])
            };
            let samples =
                read().inspect_err(|problem| eprintln!("karaoke: couldn't read {id}: {problem:#}"));
            let mut songs = songs.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(audio) = songs.get_mut(&id) {
                audio.loading = false;
                audio.failed = samples.is_err();
                audio.samples = samples.ok().map(Arc::new);
            }
        });
    }
}

impl Engine {
    /// The crossfade setting, unless Karaoke is on: mixes wait while it is.
    pub(super) fn crossfade(&self) -> f64 {
        if self.karaoke.on {
            0.0
        } else {
            self.settings.crossfade_sec
        }
    }

    /// Each look: the cut in the speaker, and the masks it needs next.
    pub(super) fn sing_ahead(&mut self) {
        let left = self.duration() - self.front.as_ref().map_or(0.0, |f| f.song.position());
        let karaoke = &mut self.karaoke;
        let Some(speaker) = &self.speaker else { return };
        if karaoke.sent != karaoke.on {
            speaker.sing(karaoke.on.then(|| karaoke.singing.clone()));
            karaoke.sent = karaoke.on;
        }
        let id = self.queue.current().map(|e| e.track.video_id.clone());
        let (Some(id), true) = (id, karaoke.on) else {
            karaoke.status = "";
            return;
        };
        let level = if karaoke.singable.as_ref() == Some(&id) {
            self.settings.karaoke_level
        } else {
            1.0
        };
        karaoke.singing.level.store(
            (level as f32).to_bits(),
            std::sync::atomic::Ordering::Relaxed,
        );
        let next = self.queue.upcoming().map(|t| t.video_id.clone());
        let seconds = self.front.as_ref().map_or(0.0, |f| f.song.position());
        let (first, second) = needed_windows(seconds);
        {
            let mut masks = karaoke
                .singing
                .masks
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if masks.id != id {
                masks.follow(&id);
                karaoke
                    .songs
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .retain(|held, _| *held == id || Some(held) == next.as_ref());
                karaoke.song(&id, |audio| {
                    audio
                        .windows
                        .iter()
                        .for_each(|(k, w)| masks.add(*k, w.clone()))
                });
            }
            masks.drop_before(seconds);
            let failed = karaoke.song(&id, |audio| audio.failed);
            karaoke.status = if failed {
                "failed"
            } else if masks.has(first) {
                "singing"
            } else {
                "preparing"
            };
        }
        karaoke.song(&id, |audio| audio.windows.retain(|k, _| *k >= first));
        if level < 1.0 {
            karaoke.ask(&id, first);
            karaoke.ask(&id, second);
        }
        if let Some(next) = next.filter(|next| *next != id && left < NEXT_FROM_END_SEC) {
            karaoke.ask(&next, 0);
            karaoke.ask(&next, 1);
        }
    }
}
