//! AutoMix analysis: one song at a time on its own thread, saved to disk so each song is
//! analysed once.

use std::{
    collections::{HashMap, VecDeque, hash_map::DefaultHasher},
    fs,
    hash::{Hash, Hasher},
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError, mpsc::Sender},
    thread,
    time::{Duration, Instant},
};

use anyhow::Result;
use ciel_audio::automix::{ANALYSIS_VERSION, Track, analyse};
use ciel_core::youtube::Download;

use super::{Order, local};
use crate::online::Online;

/// A failed analysis is asked for again after this long.
const RETRY_FAILED: Duration = Duration::from_secs(60);
/// Compressed sound kept for the loop mix to decode its bars from: the playing song and the next.
const KEEP_BYTES_FOR: usize = 2;

enum State {
    Waiting,
    Done(Arc<Track>),
    Failed(Instant),
}

#[derive(Default)]
struct Shared {
    states: HashMap<String, State>,
    queue: VecDeque<String>,
    bytes: VecDeque<(String, Arc<Vec<u8>>)>,
    running: bool,
}

#[derive(Clone)]
pub struct Analyser {
    online: Online,
    orders: Sender<Order>,
    shared: Arc<Mutex<Shared>>,
}

impl Analyser {
    pub fn new(online: Online, orders: Sender<Order>) -> Self {
        Self {
            online,
            orders,
            shared: Arc::default(),
        }
    }

    fn shared(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The analysis of `id`, if it's done.
    pub fn get(&self, id: &str) -> Option<Arc<Track>> {
        match self.shared().states.get(id) {
            Some(State::Done(track)) => Some(track.clone()),
            _ => None,
        }
    }

    /// The song's compressed sound: kept since it was analysed, or fetched again.
    pub fn sound(&self, id: &str) -> Result<Vec<u8>> {
        let shared = self.shared();
        let kept = shared.bytes.iter().find(|(kept, _)| kept == id);
        let kept = kept.map(|(_, bytes)| bytes.clone());
        drop(shared);
        kept.map_or_else(|| self.fetch(id), |bytes| Ok(bytes.to_vec()))
    }

    /// Asks for `id` to be analysed, ahead of anything already waiting.
    pub fn request(&self, id: &str) {
        // A Spotify song has no sound of its own; it is analysed once found.
        if id.starts_with(ciel_core::spotify::MARK) {
            return;
        }
        let mut shared = self.shared();
        match shared.states.get(id) {
            Some(State::Done(_) | State::Waiting) => return,
            Some(State::Failed(at)) if at.elapsed() < RETRY_FAILED => return,
            _ => {}
        }
        shared.states.insert(id.to_owned(), State::Waiting);
        shared.queue.push_front(id.to_owned());
        if !shared.running {
            shared.running = true;
            let me = self.clone();
            thread::Builder::new()
                .name("automix analysis".into())
                .spawn(move || me.run())
                .ok();
        }
    }

    fn run(&self) {
        loop {
            let Some(id) = ({
                let mut shared = self.shared();
                let next = shared.queue.pop_front();
                shared.running = next.is_some();
                next
            }) else {
                return ciel_audio::analysis::rest();
            };
            let started = Instant::now();
            let state = match self.analyse(&id) {
                Ok(track) => {
                    eprintln!(
                        "automix: {id} {:?} BPM, {:?}, grid {:.2} in {:.1?}",
                        track.bpm.map(|b| b.round()),
                        track.key_name,
                        track.grid_confidence,
                        started.elapsed()
                    );
                    State::Done(Arc::new(track))
                }
                Err(problem) => {
                    eprintln!("automix: {id} not analysed: {problem:#}");
                    State::Failed(Instant::now())
                }
            };
            self.shared().states.insert(id, state);
            let _ = self.orders.send(Order::Analysed);
        }
    }

    fn analyse(&self, id: &str) -> Result<Track> {
        let file = self.folder().join(cache_name(id));
        if let Some(track) = fs::read(&file)
            .ok()
            .and_then(|saved| serde_json::from_slice::<Track>(&saved).ok())
            .filter(|t| t.analysis_version == ANALYSIS_VERSION)
        {
            return Ok(track);
        }
        let bytes = Arc::new(self.fetch(id)?);
        {
            let mut shared = self.shared();
            shared.bytes.retain(|(kept, _)| kept != id);
            shared.bytes.push_back((id.to_owned(), bytes.clone()));
            while shared.bytes.len() > KEEP_BYTES_FOR {
                shared.bytes.pop_front();
            }
        }
        let frames = ciel_audio::decode_all(std::io::Cursor::new(bytes.to_vec()))?;
        let video = local::is_youtube(id)
            && (self.online.youtube())
                .and_then(|youtube| youtube.is_video(id))
                .unwrap_or_default();
        let track = analyse(id, &frames, video);
        fs::create_dir_all(self.folder())?;
        fs::write(&file, serde_json::to_vec(&track)?)?;
        Ok(track)
    }

    pub fn send(&self, order: Order) {
        let _ = self.orders.send(order);
    }

    fn fetch(&self, id: &str) -> Result<Vec<u8>> {
        if let Some(path) = local::place(id) {
            return Ok(fs::read(path)?);
        }
        let youtube = self.online.youtube()?;
        let download = Download::start(&youtube, id)?;
        youtube.read_all(&download.stream, |_| true)
    }

    fn folder(&self) -> PathBuf {
        self.online.profile().join("automix")
    }
}

/// The analysis cache's file for a song. A file's or add-on's ID has characters a file
/// name can't, so those are hashed.
fn cache_name(id: &str) -> String {
    if id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    {
        return format!("{id}.json");
    }
    let mut hash = DefaultHasher::new();
    id.hash(&mut hash);
    format!("{:016x}.json", hash.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_song_file_gets_a_cache_name_windows_can_hold() {
        assert_eq!(cache_name("dQw4w9WgXcQ"), "dQw4w9WgXcQ.json");
        let file = cache_name(r"file:C:\Music\a.m4a");
        assert!(file.len() == 21 && !file.contains([':', '\\']), "{file}");
        assert_ne!(file, cache_name(r"file:C:\Music\b.m4a"));
    }
}
