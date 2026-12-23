//! Sends plays to ListenBrainz, Last.fm and Resonance on a separate thread, so nothing
//! waits. Unsent plays are saved to disk.

use std::{
    sync::{
        Mutex, PoisonError,
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use anyhow::{Context, Result};
use ciel_core::{
    replay::Session,
    scrobble::{
        LASTFM_SERVER, LastFm, Pending, Queue, Resonance, Service, lastfm_begin, lastfm_finish,
        lastfm_keys, user_of,
    },
};
use serde_json::{Value, json};

use crate::{online::Online, player::Now};

/// Setting names for each account (encrypted) and its user name, as in version 2.
const LISTENBRAINZ: (&str, &str) = ("listenBrainzToken", "listenBrainzUser");
const LASTFM: (&str, &str) = ("lastfmAccount", "lastfmUser");
const RESONANCE: (&str, &str) = ("resonanceAccount", "resonanceUser");

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Account {
    ListenBrainz,
    LastFm,
    Resonance,
}

impl Account {
    fn keys(self) -> (&'static str, &'static str) {
        match self {
            Self::ListenBrainz => LISTENBRAINZ,
            Self::LastFm => LASTFM,
            Self::Resonance => RESONANCE,
        }
    }
}

enum Job {
    Counted(Box<Session>),
    Playing(Box<Session>),
    Love {
        artist: String,
        title: String,
        loved: bool,
    },
}

pub struct Scrobbler {
    online: Online,
    jobs: Sender<Job>,
    /// The song last said to be playing.
    last: Mutex<String>,
    /// The Last.fm sign-in waiting to be approved in the browser.
    pending: Mutex<Option<Pending>>,
}

impl Scrobbler {
    pub fn start(online: Online) -> Self {
        let (jobs, given) = mpsc::channel();
        let worker = online.clone();
        thread::spawn(move || {
            if let Err(problem) = work(&worker, &given) {
                eprintln!("scrobbling: {problem:#}");
            }
        });
        Self {
            online,
            jobs,
            last: Mutex::default(),
            pending: Mutex::default(),
        }
    }

    fn tell(&self, job: Job) {
        let _ = self.jobs.send(job);
    }

    /// Says what is playing, once for each song. Called from the player's thread.
    pub(crate) fn playing(&self, now: &Now) {
        let Some(track) = &now.track else { return };
        if !now.playing || now.loading {
            return;
        }
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if *last == track.video_id {
            return;
        }
        last.clone_from(&track.video_id);
        self.tell(Job::Playing(Box::new(Session {
            video_id: track.video_id.clone(),
            title: track.title.clone(),
            artist: track.artist_line(),
            album: track.album.as_ref().map(|album| album.name.clone()),
            duration_sec: track.duration_sec.unwrap_or_default(),
            ..Session::default()
        })));
    }

    /// A play that counted.
    pub(crate) fn counted(&self, play: Session) {
        self.tell(Job::Counted(Box::new(play)));
    }

    /// A song was liked or unliked.
    pub fn love(&self, artist: String, title: String, loved: bool) {
        self.tell(Job::Love {
            artist,
            title,
            loved,
        });
    }

    /// Whose account is connected.
    pub fn user(&self, account: Account) -> Option<String> {
        let store = self.online.store();
        let user = store.settings.get(account.keys().1)?.as_str()?;
        (!user.is_empty()).then(|| user.to_owned())
    }

    pub fn forget(&self, account: Account) {
        let keys = account.keys();
        let _ = self.online.keep_secret(keys.0, "");
        self.online.keep(keys.1, Value::Null);
    }

    fn keep(&self, account: Account, secret: &str, user: &str) -> Result<()> {
        let keys = account.keys();
        self.online.keep_secret(keys.0, secret)?;
        self.online.keep(keys.1, json!(user));
        Ok(())
    }

    /// Connects with a user token. Asks ListenBrainz, so call it off the window.
    pub fn connect_listenbrainz(&self, token: &str) -> Result<()> {
        let token = token.trim();
        let user = user_of(token)?;
        self.keep(Account::ListenBrainz, token, &user)
    }

    pub fn connect_resonance(&self, server: &str, user: &str, key: &str) -> Result<()> {
        let account = Resonance::connect(server, user, key)?;
        let sealed = serde_json::to_string(&account).context("the account can’t be written")?;
        self.keep(Account::Resonance, &sealed, &account.user)
    }

    /// Last.fm's keys when this build carries them; otherwise the person types their own.
    pub fn lastfm_built_in() -> bool {
        lastfm_keys().is_some()
    }

    /// Opens Last.fm's approval page. [`Self::lastfm_finish`] follows once it is approved.
    pub fn lastfm_begin(&self, key: &str, secret: &str) -> Result<()> {
        let (key, secret) = lastfm_keys().unwrap_or((key.trim(), secret.trim()));
        let begun = lastfm_begin(LASTFM_SERVER, key, secret)?;
        ciel_platform::open::link(&begun.address)?;
        *self.pending.lock().unwrap_or_else(PoisonError::into_inner) = Some(begun);
        Ok(())
    }

    pub fn lastfm_finish(&self) -> Result<()> {
        let pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        let waiting = pending.as_ref().context("Start again with Connect")?;
        let account = lastfm_finish(waiting)?;
        let sealed = serde_json::to_string(&account).context("the account can’t be written")?;
        self.keep(Account::LastFm, &sealed, &account.user)
    }
}

fn account<T: serde::de::DeserializeOwned>(online: &Online, key: &str) -> Option<T> {
    serde_json::from_str(&online.secret(key)?).ok()
}

fn connected(online: &Online) -> Vec<Service> {
    let listenbrainz = online.secret(LISTENBRAINZ.0).map(Service::ListenBrainz);
    let lastfm = account::<LastFm>(online, LASTFM.0).map(Service::LastFm);
    let resonance = account::<Resonance>(online, RESONANCE.0).map(Service::Resonance);
    [listenbrainz, lastfm, resonance]
        .into_iter()
        .flatten()
        .collect()
}

fn work(online: &Online, jobs: &Receiver<Job>) -> Result<()> {
    let mut queue = Queue::open(online.profile())?;
    // Send whatever was left over from last time first.
    send(online, &mut queue)?;
    for job in jobs {
        match job {
            Job::Counted(play) => {
                let services: Vec<&str> = connected(online).iter().map(Service::name).collect();
                queue.add(&services, &play)?;
                send(online, &mut queue)?;
            }
            Job::Playing(play) => {
                for service in connected(online) {
                    if let Err(problem) = service.send(&play, true) {
                        eprintln!("{}: {problem}", service.name());
                    }
                }
            }
            Job::Love {
                artist,
                title,
                loved,
            } => {
                if let Some(lastfm) = account::<LastFm>(online, LASTFM.0)
                    && let Err(problem) = lastfm.love(&artist, &title, loved)
                {
                    eprintln!("Last.fm: {problem}");
                }
            }
        }
    }
    Ok(())
}

fn send(online: &Online, queue: &mut Queue) -> Result<()> {
    // If the key store is locked, plays wait; only plays for removed accounts are
    // dropped.
    if !online.can_unseal() {
        return Ok(());
    }
    let services = connected(online);
    queue.send(|name, play| {
        let service = services.iter().find(|service| service.name() == name)?;
        Some(service.send(play, false))
    })?;
    Ok(())
}
