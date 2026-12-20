//! AutoMix's analyses: one song at a time on a thread of its own, each kept on disk so a
//! song is studied once. Ciel Desktop's `analysis/analyzer.ts`.

use std::{
    collections::{HashMap, VecDeque},
    fs,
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

    /// The song's compressed sound, if it's still kept.
    pub fn bytes(&self, id: &str) -> Option<Arc<Vec<u8>>> {
        self.shared()
            .bytes
            .iter()
            .find(|(kept, _)| kept == id)
            .map(|(_, bytes)| bytes.clone())
    }

    /// Asks for `id` to be analysed, ahead of anything already waiting.
    pub fn request(&self, id: &str) {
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
                return;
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
        let file = self.folder().join(format!("{id}.json"));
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
        // shortcut: no song is taken for a music video (2.x asked YouTube); its loops trust
        // the vocal mask like any other song's. Mark them when the stream says which it is.
        let track = analyse(id, &frames, false);
        fs::create_dir_all(self.folder())?;
        fs::write(&file, serde_json::to_vec(&track)?)?;
        Ok(track)
    }

    pub fn send(&self, order: Order) {
        let _ = self.orders.send(order);
    }

    pub fn fetch(&self, id: &str) -> Result<Vec<u8>> {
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
