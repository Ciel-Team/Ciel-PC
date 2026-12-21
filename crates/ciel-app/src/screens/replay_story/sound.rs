//! The story's sound, as on the phone and in 2.x: a moment of each page's song, faded in
//! at three quarters of the volume, with the song playing paused meanwhile.

use std::{
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    thread,
    time::Duration,
};

use anyhow::Result;
use ciel_audio::{Song, Speaker};

use crate::{
    online::Online,
    player::{Loaded, open_now},
};

/// What the clip is doing, for the story to show.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Heard {
    Loading,
    Playing,
    Failed,
}

type Told = Box<dyn Fn(Heard) + Send>;

enum Ask {
    Play {
        id: String,
        seconds: f64,
        volume: f32,
        told: Told,
    },
    Opened(u64, Result<Loaded>),
    Pause(bool),
    Stop,
}

/// The clip player: its own thread keeps the speaker, which can't change threads.
#[derive(Clone)]
pub struct Clips(Sender<Ask>);

const FADE_STEPS: u32 = 10;
const FADE_STEP: Duration = Duration::from_millis(40);

impl Clips {
    pub fn new(online: Online) -> Self {
        let (asks, heard) = channel();
        let again = asks.clone();
        thread::Builder::new()
            .name("replay story".into())
            .spawn(move || run(&online, &again, &heard))
            .expect("no room for another thread");
        Self(asks)
    }

    /// Plays `seconds` into the song at `volume`, telling `told` how it goes.
    pub fn play(
        &self,
        id: String,
        seconds: f64,
        volume: f32,
        told: impl Fn(Heard) + Send + 'static,
    ) {
        let told = Box::new(told);
        let _ = self.0.send(Ask::Play {
            id,
            seconds,
            volume,
            told,
        });
    }

    pub fn pause(&self, paused: bool) {
        let _ = self.0.send(Ask::Pause(paused));
    }

    pub fn stop(&self) {
        let _ = self.0.send(Ask::Stop);
    }
}

struct Playing {
    speaker: Speaker,
    // Kept so the song keeps reading.
    _song: Song,
    step: u32,
}

fn run(online: &Online, asks: &Sender<Ask>, heard: &Receiver<Ask>) {
    let mut ticket = 0;
    let mut wanted: Option<(f32, Told)> = None;
    let mut playing: Option<Playing> = None;
    let mut paused = false;
    loop {
        let fading = playing.as_ref().is_some_and(|p| p.step < FADE_STEPS);
        let ask = match fading {
            true => heard.recv_timeout(FADE_STEP),
            false => heard.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match ask {
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                if let (Some(p), Some((volume, _))) = (playing.as_mut(), wanted.as_ref()) {
                    p.step += 1;
                    let level = volume * p.step as f32 / FADE_STEPS as f32;
                    p.speaker.set_volume(f64::from(level));
                }
            }
            Ok(Ask::Play {
                id,
                seconds,
                volume,
                told,
            }) => {
                playing = None;
                ticket += 1;
                told(Heard::Loading);
                wanted = Some((volume, told));
                let (asks, online, mine) = (asks.clone(), online.clone(), ticket);
                thread::spawn(move || {
                    let _ = asks.send(Ask::Opened(mine, open_now(&online, &id, seconds)));
                });
            }
            Ok(Ask::Opened(mine, loaded)) if mine == ticket => {
                let Some((_, told)) = wanted.as_ref() else {
                    continue;
                };
                match loaded.and_then(start) {
                    Ok((speaker, song)) => {
                        speaker.pause(paused);
                        told(Heard::Playing);
                        playing = Some(Playing {
                            speaker,
                            _song: song,
                            step: 0,
                        });
                    }
                    Err(problem) => {
                        eprintln!("replay story: {problem:#}");
                        told(Heard::Failed);
                    }
                }
            }
            Ok(Ask::Opened(..)) => {}
            Ok(Ask::Pause(now)) => {
                paused = now;
                if let Some(p) = &playing {
                    p.speaker.pause(now);
                }
            }
            Ok(Ask::Stop) => {
                ticket += 1;
                playing = None;
                wanted = None;
            }
        }
    }
}

fn start(loaded: Loaded) -> Result<(Speaker, Song)> {
    // shortcut: a second stream of its own, so with Exclusive output on it can't open and
    // says so; mix it into the player's own stream if that matters.
    let speaker = Speaker::open()?;
    speaker.set_volume(0.0);
    speaker.play(loaded.voice);
    Ok((speaker, loaded.song))
}
