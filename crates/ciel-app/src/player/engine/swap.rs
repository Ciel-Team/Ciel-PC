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
        let ticket = self.loader.load(&version.track.video_id, from);
        self.swap = Some(Swap {
            ticket,
            entry,
            version,
        });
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
        // The old version played on meanwhile.
        self.from = swap.version.landing(self.position());
        self.reporter.finish();
        (self.problem, self.finished) = (None, false);
        self.queue.replace(swap.version.track);
        self.begin(loaded, if self.playing { FADE } else { 0.0 });
    }
}
