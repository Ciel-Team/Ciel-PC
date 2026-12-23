//! Karaoke while it is on. The song is downloaded and decoded separately, and its voice
//! masks are computed one window at a time just ahead of playback. Only songs with
//! word-timed lyrics are processed, AutoMix and crossfades pause, and starting another
//! song turns it off.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, PoisonError},
    thread,
};

use anyhow::Result;
use ciel_audio::{
    analysis::resample::resample,
    karaoke::{LATENCY, MODEL_RATE, STEP_SEC, Singing, WINDOW_SAMPLES, Window, needed_windows},
};

use super::Engine;
use crate::player::analyser::Analyser;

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
    /// The song it was switched on for.
    pub song: Option<String>,
    /// The song whose lyrics are timed word by word: the only one cut.
    pub singable: Option<String>,
    /// A phone switched it on, which cuts the song whatever its lyrics are like.
    pub asked_by_phone: bool,
    singing: Singing,
    songs: Songs,
    /// The speaker has the cut: false again when a new one opens.
    pub sent: bool,
    /// One of "", "preparing", "singing" or "failed".
    pub status: &'static str,
}

impl Karaoke {
    pub fn new(analyser: Analyser, level: f64) -> Self {
        let singing = Singing::new(level as f32);
        Self {
            analyser,
            on: false,
            song: None,
            singable: None,
            asked_by_phone: false,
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

    fn audio<T>(&self, id: &str, read: impl FnOnce(&mut Audio) -> T) -> T {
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
        let samples = self.audio(id, |audio| {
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
                .then(|| crate::models::voice_mask(&left, &right))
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
                let frames = ciel_audio::decode_all(std::io::Cursor::new(analyser.sound(&id)?))?;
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
    /// The crossfade setting, unless Karaoke is on or the sleep timer waits for the song to end.
    pub(super) fn crossfade(&self) -> f64 {
        let after_song = self.sleep == Some(super::sleep::Sleep::AfterSong);
        if self.karaoke.on || after_song {
            0.0
        } else {
            self.settings.crossfade_sec
        }
    }

    /// Each look: the cut in the speaker, and the masks it needs next.
    pub(super) fn sing_ahead(&mut self) {
        let id = self.queue.current().map(|e| e.track.video_id.clone());
        let karaoke = &mut self.karaoke;
        if karaoke.on && karaoke.song.is_none() {
            karaoke.song = id.clone();
        }
        karaoke.on &= karaoke.song == id;
        let Some(speaker) = &self.speaker else { return };
        if karaoke.sent != karaoke.on {
            speaker.sing(karaoke.on.then(|| karaoke.singing.clone()));
            karaoke.sent = karaoke.on;
        }
        let (Some(id), true) = (id, karaoke.on) else {
            karaoke.status = "";
            return;
        };
        let level = if karaoke.asked_by_phone || karaoke.singable.as_ref() == Some(&id) {
            self.settings.karaoke_level
        } else {
            1.0
        };
        karaoke.singing.level.store(
            (level as f32).to_bits(),
            std::sync::atomic::Ordering::Relaxed,
        );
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
                    .retain(|held, _| *held == id);
                karaoke.audio(&id, |audio| {
                    audio
                        .windows
                        .iter()
                        .for_each(|(k, w)| masks.add(*k, w.clone()))
                });
            }
            masks.drop_before(seconds);
            let failed = karaoke.audio(&id, |audio| audio.failed);
            karaoke.status = if failed {
                "failed"
            } else if masks.has(first) {
                "singing"
            } else {
                "preparing"
            };
        }
        karaoke.audio(&id, |audio| audio.windows.retain(|k, _| *k >= first));
        if level < 1.0 {
            karaoke.ask(&id, first);
            karaoke.ask(&id, second);
        }
    }
}
