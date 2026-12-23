//! Tracks downloads in progress: how far each song and album got, what failed, and
//! cancelling them.

use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
};

use anyhow::Result;
use ciel_core::{downloads::Downloads, model::Track};

use crate::{files, motion::Covers, online::Online};

/// How many of an album's songs come down at once.
const TOGETHER: usize = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct Active {
    pub track: Track,
    /// Of the song's file, from 0 to 1.
    pub fraction: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Batch {
    pub id: String,
    pub title: String,
    pub total: usize,
    pub completed: usize,
    pub songs: Vec<String>,
}

impl Batch {
    /// Of the whole album, counting partly downloaded songs.
    pub fn fraction(&self, active: &[Active]) -> f64 {
        let under_way = active
            .iter()
            .filter(|one| self.songs.contains(&one.track.video_id));
        let got: f64 = under_way.map(|one| one.fraction).sum();
        ((self.completed as f64 + got) / self.total.max(1) as f64).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Queue {
    pub active: Vec<Active>,
    pub batches: Vec<Batch>,
    pub failed: Vec<Track>,
    /// Counts the songs saved, so lists know to look again.
    pub saved: u64,
}

#[derive(Default)]
struct State {
    queue: Queue,
    /// Songs and albums asked to stop.
    stopping: HashSet<String>,
}

/// How a song's download ended.
#[derive(Debug, PartialEq)]
pub enum Done {
    Saved(PathBuf),
    Stopped,
    /// It was already coming.
    Busy,
    Failed,
}

/// How far a download got; it goes on while this answers true.
pub type Going<'a> = dyn FnMut(f64) -> bool + 'a;

#[derive(Clone, Default)]
pub struct Downloading(Arc<Mutex<State>>);

impl Downloading {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn queue(&self) -> Queue {
        self.state().queue.clone()
    }

    pub fn cancel(&self, id: &str) {
        let mut state = self.state();
        if state
            .queue
            .active
            .iter()
            .any(|one| one.track.video_id == id)
        {
            state.stopping.insert(id.to_owned());
        }
    }

    pub fn cancel_album(&self, id: &str) {
        let mut state = self.state();
        let Some(at) = state.queue.batches.iter().position(|one| one.id == id) else {
            return;
        };
        let batch = state.queue.batches.remove(at);
        state.stopping.insert(batch.id);
        let coming: Vec<String> = state
            .queue
            .active
            .iter()
            .map(|one| one.track.video_id.clone())
            .filter(|id| batch.songs.contains(id))
            .collect();
        state.stopping.extend(coming);
    }

    /// Forgets a failure.
    pub fn dismiss(&self, id: &str) {
        self.state().queue.failed.retain(|one| one.video_id != id);
    }

    /// Saves a song. Takes as long as the download.
    pub fn song(
        &self,
        online: &Online,
        covers: &Covers,
        downloads: &Downloads,
        track: &Track,
    ) -> Done {
        self.run(track, |going| {
            files::save(online, covers, downloads, track, going)
        })
    }

    /// Saves an album's songs, two at a time. Returns how many of them were saved, or
    /// none if it was cancelled or is coming already.
    pub fn album(
        &self,
        online: &Online,
        covers: &Covers,
        downloads: &Downloads,
        id: &str,
        title: &str,
        tracks: &[Track],
    ) -> Option<usize> {
        self.all(id, title, tracks, |track, going| {
            files::save(online, covers, downloads, track, going)
        })
    }

    fn run(&self, track: &Track, save: impl FnOnce(&mut Going) -> Result<PathBuf>) -> Done {
        let id = track.video_id.as_str();
        {
            let mut state = self.state();
            if state
                .queue
                .active
                .iter()
                .any(|one| one.track.video_id == id)
            {
                return Done::Busy;
            }
            state.queue.failed.retain(|one| one.video_id != id);
            state.stopping.remove(id);
            state.queue.active.push(Active {
                track: track.clone(),
                fraction: 0.0,
            });
        }
        let saved = save(&mut |fraction| {
            let mut state = self.state();
            let mut active = state.queue.active.iter_mut();
            if let Some(one) = active.find(|one| one.track.video_id == id) {
                one.fraction = fraction.clamp(0.0, 1.0);
            }
            !state.stopping.contains(id)
        });
        let mut state = self.state();
        state.queue.active.retain(|one| one.track.video_id != id);
        let stopped = state.stopping.remove(id);
        match saved {
            Ok(path) => {
                state.queue.saved += 1;
                Done::Saved(path)
            }
            Err(_) if stopped => Done::Stopped,
            Err(problem) => {
                eprintln!("download: {problem:#}");
                state.queue.failed.push(track.clone());
                Done::Failed
            }
        }
    }

    fn all(
        &self,
        id: &str,
        title: &str,
        tracks: &[Track],
        save: impl Fn(&Track, &mut Going) -> Result<PathBuf> + Sync,
    ) -> Option<usize> {
        {
            let mut state = self.state();
            if state.queue.batches.iter().any(|one| one.id == id) {
                return None;
            }
            state.stopping.remove(id);
            state.queue.batches.push(Batch {
                id: id.to_owned(),
                title: title.to_owned(),
                total: tracks.len(),
                completed: 0,
                songs: tracks.iter().map(|one| one.video_id.clone()).collect(),
            });
        }
        let next = Mutex::new(tracks.iter());
        let done = Mutex::new(0);
        thread::scope(|scope| {
            for _ in 0..TOGETHER.min(tracks.len()) {
                scope.spawn(|| {
                    while !self.state().stopping.contains(id) {
                        let track = next.lock().unwrap_or_else(PoisonError::into_inner).next();
                        let Some(track) = track else {
                            return;
                        };
                        if let Done::Saved(_) = self.run(track, |going| save(track, going)) {
                            *done.lock().unwrap_or_else(PoisonError::into_inner) += 1;
                            let mut state = self.state();
                            let mut batches = state.queue.batches.iter_mut();
                            if let Some(batch) = batches.find(|one| one.id == id) {
                                batch.completed += 1;
                            }
                        }
                    }
                });
            }
        });
        let mut state = self.state();
        state.queue.batches.retain(|one| one.id != id);
        let cancelled = state.stopping.remove(id);
        let done = *done.lock().unwrap_or_else(PoisonError::into_inner);
        (!cancelled).then_some(done)
    }
}

#[cfg(test)]
mod tests {
    use anyhow::bail;

    use super::*;

    fn song(id: &str) -> Track {
        Track {
            video_id: id.to_owned(),
            ..Track::default()
        }
    }

    #[test]
    fn a_failure_waits_to_be_dismissed_and_a_cancel_leaves_nothing() {
        let downloading = Downloading::default();
        let done = downloading.run(&song("a"), |_| bail!("no network"));
        assert_eq!(done, Done::Failed);
        assert_eq!(downloading.queue().failed.len(), 1);
        downloading.dismiss("a");
        let done = downloading.run(&song("b"), |going| {
            assert!(going(0.25));
            assert_eq!(downloading.queue().active[0].fraction, 0.25);
            downloading.cancel("b");
            assert!(!going(0.5));
            bail!("stopped")
        });
        assert_eq!(done, Done::Stopped);
        assert_eq!(downloading.queue(), Queue::default());
    }

    #[test]
    fn an_album_counts_the_songs_it_saved() {
        let downloading = Downloading::default();
        let songs = [song("a"), song("b"), song("c")];
        let saved = downloading.all("MPREb_x", "Album", &songs, |track, _| {
            match track.video_id.as_str() {
                "b" => bail!("refused"),
                _ => Ok(PathBuf::from("saved")),
            }
        });
        assert_eq!(saved, Some(2));
        let queue = downloading.queue();
        assert_eq!((queue.saved, queue.failed.len()), (2, 1));
        assert!(queue.batches.is_empty() && queue.active.is_empty());
        let cancelled = downloading.all("MPREb_y", "Other", &songs, |_, _| {
            downloading.cancel_album("MPREb_y");
            bail!("stopped")
        });
        assert_eq!(cancelled, None);
    }
}
