//! The single handle the interface holds: it starts the player, keeps its latest state
//! and wakes anyone waiting for changes. Nothing here draws.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

use anyhow::{Context, Result};
use ciel_core::{
    choices,
    downloads::Downloads,
    migration::{self, Carried},
    model::Track,
    player::{Entry, Move, Queue, Repeat, Source, SourceKind, Tier},
    store::{Library, Store},
};
use tokio::sync::watch;

use crate::{
    connect::{Connect, Session},
    discord::Profile,
    downloading::Downloading,
    files,
    link::Link,
    models,
    motion::Covers,
    online::Online,
    party::Party,
    player::{Now, Player, Shown, local},
    replay::{Clips, Replay},
    scrobbling::Scrobbler,
};

/// What a window shows of the player.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub now: Now,
    pub queue: Vec<Entry>,
    /// Where in the queue the song is.
    pub at: usize,
}

pub struct Runtime {
    online: Online,
    player: Arc<Player>,
    heard: watch::Receiver<Snapshot>,
    replay: Replay,
    clips: Clips,
    scrobbler: Arc<Scrobbler>,
    presence: Profile,
    party: Party,
    connect: Connect,
    link: Link,
    covers: Covers,
    downloads: Option<Downloads>,
    downloading: Downloading,
    carried: Option<Carried>,
}

impl Runtime {
    /// Opens a profile and starts its player. `music` is the user's `Music/Ciel` folder,
    /// if any.
    pub fn open(profile: &Path, music: Option<PathBuf>) -> Result<Self> {
        let library = Library::open(profile, music)
            .context("neither the Music folder nor app data can be written to")?;
        let mut store = Store::open(profile, &library)?;
        // Import version 2's export if there is one; if that fails, try again next time.
        let carried = migration::import(profile, &mut store, &library.root)
            .inspect_err(|problem| eprintln!("migration: {problem:#}"))
            .ok()
            .flatten();
        models::find_in(profile);
        choices::load(&store.settings);
        let mut runtime = Self::start(Online::new(profile, store))?;
        runtime.carried = carried;
        let downloads = Downloads::new(&library);
        // So a downloaded song plays from its file from the start.
        let found = downloads.clone();
        std::thread::spawn(move || files::downloaded(&found));
        runtime.downloads = Some(downloads);
        runtime.link.keep_music_in(library.root.clone());
        Ok(runtime)
    }

    pub fn start(online: Online) -> Result<Self> {
        let (say, heard) = watch::channel(Snapshot::default());
        let replay = Replay::open(online.profile());
        let clips = Clips::new(online.clone());
        let recording = replay.clone();
        let scrobbler = Arc::new(Scrobbler::start(online.clone()));
        let sending = scrobbler.clone();
        let presence = Profile::default();
        let (on, options) = Profile::read(&online);
        presence.turn(on, options);
        let showing = presence.clone();
        let party = Party::new();
        let together = party.clone();
        let phones: Arc<OnceLock<Session>> = Arc::default();
        let listening = phones.clone();
        let player = Player::start(online.clone(), move |shown| {
            together.look(&shown);
            if let Some(connect) = listening.get() {
                connect.look(&shown);
            }
            if let Shown::Now(now) = &shown {
                if let Some(play) = recording.look(now) {
                    sending.counted(play);
                }
                sending.playing(now);
                showing.look(now);
            }
            say.send_modify(|snapshot| match shown {
                Shown::Now(now) => snapshot.now = *now,
                Shown::Queue(queue, at) => (snapshot.queue, snapshot.at) = (queue, at),
            });
        })?;
        let player = Arc::new(player);
        party.run(player.clone());
        let connect = Connect::new(&online, &player);
        let _ = phones.set(connect.session().clone());
        let link = Link::new(
            &online,
            &player,
            heard.clone(),
            party.watch(),
            connect.clone(),
        );
        Ok(Self {
            online,
            player,
            heard,
            replay,
            clips,
            scrobbler,
            presence,
            party,
            connect,
            link,
            covers: Covers::default(),
            downloads: None,
            downloading: Downloading::default(),
            carried: None,
        })
    }

    pub fn player(&self) -> &Player {
        &self.player
    }

    pub fn online(&self) -> &Online {
        &self.online
    }

    pub fn snapshot(&self) -> Snapshot {
        self.heard.borrow().clone()
    }

    /// For waiting on changes; `changed` on it resolves each time there is something new.
    pub fn subscribe(&self) -> watch::Receiver<Snapshot> {
        self.heard.clone()
    }

    /// Plays these files in order, from the first.
    pub fn play_files(&self, files: &[PathBuf]) {
        let tracks: Vec<_> = files
            .iter()
            .map(|file| local::track_of(file, &ciel_audio::tags(file).unwrap_or_default()))
            .collect();
        let source = Source {
            title: "Files".into(),
            kind: SourceKind::Other,
            id: None,
        };
        self.play_list(tracks, 0, source);
    }

    /// What came over from Ciel 2 when this profile was opened.
    pub fn carried(&self) -> Option<&Carried> {
        self.carried.as_ref()
    }

    /// Starts a list at one of its songs.
    pub fn play_list(&self, tracks: Vec<Track>, at: usize, source: Source) {
        self.player
            .edit(move |queue, _| queue.play_list(tracks, at, &source));
    }

    pub fn shuffle_list(&self, tracks: Vec<Track>, source: Source) {
        self.player
            .edit(move |queue, _| queue.shuffle_list(tracks, &source));
    }

    pub fn play_one(&self, track: Track, source: Source) {
        self.player
            .edit(move |queue, _| queue.play_one(track, &source));
    }

    /// "Play Next" when `next`, else "Add to Queue".
    pub fn add(&self, tracks: Vec<Track>, next: bool) {
        self.player
            .edit(move |queue, _| queue.add(tracks, None, next));
    }

    pub fn next(&self) {
        self.player.edit(|queue, _| queue.next(false));
    }

    /// Whether this song is playing on AutoPlay's choice, with another after it.
    pub fn playing_suggested(&self, id: &str) -> bool {
        let heard = self.heard.borrow();
        heard
            .queue
            .get(heard.at)
            .is_some_and(|entry| entry.track.video_id == id && entry.tier == Tier::Autoplay)
            && heard.at + 1 < heard.queue.len()
    }

    /// To the start of the song, or to the one before it.
    pub fn back(&self) {
        self.player.edit(Queue::back);
    }

    pub fn toggle_shuffle(&self) {
        self.change(Queue::toggle_shuffle);
    }

    pub fn cycle_repeat(&self) {
        self.change(|queue| {
            queue.set_repeat(match queue.repeat() {
                Repeat::Off => Repeat::All,
                Repeat::All => Repeat::One,
                Repeat::One => Repeat::Off,
            });
        });
    }

    pub fn toggle_autoplay(&self) {
        self.change(|queue| queue.set_autoplay(!queue.has_autoplay()));
    }

    /// Plays the song at this place in the queue.
    pub fn jump(&self, place: usize) {
        self.player.edit(move |queue, _| queue.jump(place));
    }

    pub fn remove(&self, place: usize) {
        self.change(move |queue| queue.remove(place));
    }

    pub fn clear(&self) {
        self.change(Queue::clear);
    }

    /// Moves a song in the queue, as dragging it does.
    pub fn reorder(&self, from: usize, to: usize) {
        self.change(move |queue| queue.reorder(from, to));
    }

    /// A change to the queue that leaves the song playing as it is.
    fn change(&self, change: impl FnOnce(&mut Queue) + Send + 'static) {
        self.player.edit(move |queue, _| {
            change(queue);
            Move::Stay
        });
    }

    /// Saves where the song was and what is in the profile. Safe to call twice.
    pub fn close(&self) {
        self.player.close();
        if let Some(play) = self.replay.finish() {
            self.scrobbler.counted(play);
        }
        let session = self.online.save_session();
        if let Err(problem) = self.online.store().save().and(session) {
            eprintln!("saving: {problem:#}");
        }
    }

    /// Where downloads go; none for a runtime started without a library.
    pub fn downloads(&self) -> Option<&Downloads> {
        self.downloads.as_ref()
    }

    /// The downloads under way.
    pub fn downloading(&self) -> &Downloading {
        &self.downloading
    }

    /// The phones, and the music between them and this computer.
    pub fn connect(&self) -> &Connect {
        &self.connect
    }

    /// The phones and TVs that pair with this computer, and files to and from them.
    pub fn link(&self) -> &Link {
        &self.link
    }

    /// Moving covers and Apple's artist pictures.
    pub fn covers(&self) -> &Covers {
        &self.covers
    }

    /// Listen Together.
    pub fn party(&self) -> &Party {
        &self.party
    }

    /// The song playing, on the person's Discord profile.
    pub fn discord(&self) -> &Profile {
        &self.presence
    }

    pub fn scrobbler(&self) -> &Scrobbler {
        &self.scrobbler
    }

    /// Plays the Replay story's song clips on its own stream.
    pub fn clips(&self) -> &Clips {
        &self.clips
    }

    pub fn replay(&self) -> &Replay {
        &self.replay
    }

    /// The cover inside a song's file, PNG or JPEG.
    pub fn cover(&self, id: &str) -> Option<Arc<[u8]>> {
        let file = local::place(id)?;
        ciel_audio::cover(&file).ok().flatten().map(Into::into)
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.close();
    }
}
