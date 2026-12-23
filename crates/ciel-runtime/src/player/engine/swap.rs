//! Convert to Video and Convert to Audio: the song playing, swapped for its other version.

use anyhow::Result;
use ciel_core::youtube::Version;

use super::{super::loading::Loaded, Engine};

/// How long one version fades into the other.
const FADE: f64 = 1.0;

/// The other version, on its way while this one plays on.
pub struct Swap {
    pub ticket: u64,
    entry: u64,
    version: Version,
}

impl Engine {
    /// `id` is the song it was asked for, which may be over by now.
    pub(super) fn swap(&mut self, id: &str, version: Version) {
        let Some(entry) = self.queue.current().filter(|e| e.track.video_id == id) else {
            return;
        };
        let entry = entry.id;
        let from = version.landing(self.position());
        let ticket = self.loader.load(&version.track, from);
        self.swap = Some(Swap {
            ticket,
            entry,
            version,
        });
    }

    /// A better copy of a song than the one it started on, found while it played.
    pub(super) fn better(&mut self, id: &str, loaded: Loaded) {
        let current = self.queue.current();
        let current = current.is_some_and(|entry| entry.track.video_id == id);
        if current && self.front.is_some() && self.swap.is_none() {
            self.cancel_mix();
            self.from = self.position();
            self.begin(loaded, if self.playing { FADE } else { 0.0 });
        } else if let Some(next) = self.next.as_mut().filter(|next| next.id == id) {
            next.loaded = Some(Ok(loaded));
        }
    }

    /// The song playing, loaded afresh where it has got to.
    pub(super) fn reload(&mut self) {
        if self.front.is_some() {
            let playing = self.playing;
            self.load(self.position(), FADE);
            self.playing = playing;
        }
    }

    pub(super) fn swapped(&mut self, swap: Swap, loaded: Result<Loaded>) {
        if self.queue.current().is_none_or(|e| e.id != swap.entry) {
            return;
        }
        let loaded = match loaded {
            Ok(loaded) => loaded,
            Err(problem) => {
                self.problem = Some(format!("{problem:#}"));
                return;
            }
        };
        // The old version kept playing in the meantime.
        self.from = swap.version.landing(self.position());
        self.reporter.finish();
        (self.problem, self.finished) = (None, false);
        self.queue.replace(swap.version.track);
        self.begin(loaded, if self.playing { FADE } else { 0.0 });
    }
}
