//! One open song. A separate thread decodes it slightly ahead of playback.

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::Ordering::Relaxed,
        mpsc::{Receiver, Sender, SyncSender, channel, sync_channel},
    },
    thread,
};

use anyhow::{Context, Result};
use symphonia::core::io::MediaSource;

use crate::{
    Frame, RATE,
    decode::Sound,
    mix::{Heard, Voice},
};

/// How much sound is buffered, so a short internet slowdown is not heard.
const AHEAD: usize = 10 * RATE as usize;

pub struct Song {
    decoder: Sender<Start>,
    from: f64,
    heard: Arc<Heard>,
    problem: Arc<Mutex<Option<String>>>,
    format: crate::Format,
}

struct Start {
    from: f64,
    out: SyncSender<Frame>,
}

impl Song {
    /// Reads the start of the file, so this may take a moment.
    pub fn open(source: impl MediaSource + 'static, from: f64) -> Result<(Self, Voice)> {
        let sound = Sound::open(source)?;
        let (decoder, starts) = channel();
        let mut song = Self {
            decoder,
            from,
            heard: Arc::default(),
            problem: Arc::default(),
            format: sound.format.clone(),
        };
        let problem = song.problem.clone();
        thread::Builder::new()
            .name("decoder".into())
            .spawn(move || decode(sound, &starts, &problem))
            .context("no room for another thread")?;
        let voice = song.seek(from);
        Ok((song, voice))
    }

    /// What the file's sound is, before Ciel turns it into its own.
    pub fn format(&self) -> &crate::Format {
        &self.format
    }

    /// The old song goes silent once the new one is playing in its place.
    pub fn seek(&mut self, seconds: f64) -> Voice {
        let (out, frames) = sync_channel(AHEAD);
        self.from = seconds.max(0.0);
        self.heard = Arc::default();
        // If the decoder is gone, the voice ends at once and `problem` says why.
        let _ = self.decoder.send(Start {
            from: self.from,
            out,
        });
        Voice {
            frames,
            heard: self.heard.clone(),
            start: (self.from * f64::from(RATE)).round() as u64,
        }
    }

    /// How many frames of the outgoing song will have played at `seconds`, for timing a
    /// mix.
    pub fn frame_at(&self, seconds: f64) -> u64 {
        ((seconds - self.from).max(0.0) * f64::from(RATE)).round() as u64
    }

    /// The second being heard.
    pub fn position(&self) -> f64 {
        self.from + self.heard.frames.load(Relaxed) as f64 / f64::from(RATE)
    }

    pub fn ended(&self) -> bool {
        self.heard.ended.load(Relaxed)
    }

    /// The speakers are waiting for sound to arrive.
    pub fn waiting(&self) -> bool {
        self.heard.waiting.load(Relaxed)
    }

    /// Why the sound stopped early, if it did.
    pub fn problem(&self) -> Option<String> {
        let problem = self.problem.lock();
        problem.unwrap_or_else(PoisonError::into_inner).clone()
    }
}

fn decode(mut sound: Sound, starts: &Receiver<Start>, problem: &Mutex<Option<String>>) {
    let mut untouched = true;
    while let Ok(start) = starts.recv() {
        // Only the latest of several quick seeks counts.
        let start = starts.try_iter().last().unwrap_or(start);
        *problem.lock().unwrap_or_else(PoisonError::into_inner) = None;
        let needs_seek = start.from > 0.0 || !untouched;
        untouched = false;
        if let Err(error) = play(&mut sound, &start, needs_seek) {
            let text = format!("{:#}", error);
            *problem.lock().unwrap_or_else(PoisonError::into_inner) = Some(text);
        }
    }
}

/// Runs until the song ends or it is no longer wanted.
fn play(sound: &mut Sound, start: &Start, needs_seek: bool) -> Result<()> {
    if needs_seek {
        sound.seek(start.from)?;
    }
    while let Some(frames) = sound.next()? {
        for frame in frames {
            if start.out.send(frame).is_err() {
                return Ok(());
            }
        }
    }
    Ok(())
}
