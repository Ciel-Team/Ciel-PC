//! Sending plays to ListenBrainz, Last.fm and Resonance. One thread does it, so neither the
//! window nor the player waits, and what can't be sent yet waits on disk.

use std::{
    sync::{
        Mutex, OnceLock, PoisonError,
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use anyhow::{Context, Result};
use ciel_core::{
    replay::Session,
    scrobble::{
        LASTFM_SERVER, LastFm, Pending, Queue, Resonance, Service, lastfm_begin, lastfm_finish,
        lastfm_keys,
    },
};
use serde_json::{Value, json};
use slint::ComponentHandle;

use super::{Screen, preferences::LISTENBRAINZ};
use crate::{App, Scrobbling, online::Online, player::Now};

/// Where each account is kept, sealed. ListenBrainz's is `preferences`'.
const LASTFM: &str = "lastfmAccount";
const LASTFM_USER: &str = "lastfmUser";
const RESONANCE: &str = "resonanceAccount";
const RESONANCE_USER: &str = "resonanceUser";

enum Job {
    Counted(Box<Session>),
    Playing(Box<Session>),
    Love {
        artist: String,
        title: String,
        loved: bool,
    },
}

static JOBS: OnceLock<Sender<Job>> = OnceLock::new();

fn tell(job: Job) {
    if let Some(jobs) = JOBS.get() {
        let _ = jobs.send(job);
    }
}

/// Says what is playing, once for each song. Called from the player's thread.
pub(super) fn look(now: &Now) {
    static LAST: Mutex<String> = Mutex::new(String::new());
    let Some(track) = &now.track else { return };
    if !now.playing || now.loading {
        return;
    }
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    if *last == track.video_id {
        return;
    }
    last.clone_from(&track.video_id);
    tell(Job::Playing(Box::new(Session {
        video_id: track.video_id.clone(),
        title: track.title.clone(),
        artist: track.artist_line(),
        album: track.album.as_ref().map(|album| album.name.clone()),
        duration_sec: track.duration_sec.unwrap_or_default(),
        ..Session::default()
    })));
}

/// A song got its star, or lost it.
pub(super) fn love(artist: String, title: String, loved: bool) {
    tell(Job::Love {
        artist,
        title,
        loved,
    });
}

fn account<T: serde::de::DeserializeOwned>(online: &Online, key: &str) -> Option<T> {
    serde_json::from_str(&online.secret(key)?).ok()
}

fn connected(online: &Online) -> Vec<Service> {
    let listenbrainz = online.secret(LISTENBRAINZ).map(Service::ListenBrainz);
    let lastfm = account::<LastFm>(online, LASTFM).map(Service::LastFm);
    let resonance = account::<Resonance>(online, RESONANCE).map(Service::Resonance);
    [listenbrainz, lastfm, resonance]
        .into_iter()
        .flatten()
        .collect()
}

fn work(online: &Online, jobs: &Receiver<Job>) -> Result<()> {
    let mut queue = Queue::open(online.profile())?;
    // Whatever waited since last time goes first.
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
                if let Some(lastfm) = account::<LastFm>(online, LASTFM)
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
    // With a locked key store the plays wait: only a forgotten account's are dropped.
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

pub(super) fn join(app: &App, screen: &Screen) {
    let (jobs, given) = mpsc::channel();
    if JOBS.set(jobs).is_ok() {
        let online = screen.online.clone();
        thread::spawn(move || {
            if let Err(problem) = work(&online, &given) {
                eprintln!("scrobbling: {problem:#}");
            }
        });
    }
    screen
        .replay
        .on_counted(|play| tell(Job::Counted(Box::new(play.clone()))));

    let view = app.global::<Scrobbling>();
    let user = |key: &str| {
        let store = screen.online.store();
        let user = store.settings.get(key).and_then(Value::as_str);
        user.unwrap_or_default().to_owned()
    };
    view.set_lastfm_user(user(LASTFM_USER).into());
    view.set_resonance_user(user(RESONANCE_USER).into());
    view.set_lastfm_built_in(lastfm_keys().is_some());
    lastfm(app, screen);
    resonance(app, screen);
}

/// Keeps an account sealed, with its user's name beside it for the screen.
fn keep<T: serde::Serialize>(
    online: &Online,
    keys: (&str, &str),
    account: &T,
    user: &str,
) -> Result<()> {
    let account = serde_json::to_string(account).context("the account can’t be written")?;
    online.keep_secret(keys.0, &account)?;
    online.keep(keys.1, json!(user));
    Ok(())
}

fn forget(online: &Online, keys: (&str, &str)) {
    let _ = online.keep_secret(keys.0, "");
    online.keep(keys.1, Value::Null);
}

fn lastfm(app: &App, screen: &Screen) {
    // The sign-in waiting to be approved.
    let pending = std::sync::Arc::new(Mutex::new(None::<Pending>));
    let view = app.global::<Scrobbling>();

    let (on, waits) = (screen.clone(), pending.clone());
    view.on_lastfm_connect(move |key, secret| {
        let (key, secret) = match lastfm_keys() {
            Some((key, secret)) => (key.to_owned(), secret.to_owned()),
            None => (key.to_string(), secret.to_string()),
        };
        let waits = waits.clone();
        on.away(
            move |_| lastfm_begin(LASTFM_SERVER, &key, &secret),
            move |app, begun| {
                let view = app.global::<Scrobbling>();
                let begun = begun.and_then(|begun| {
                    ciel_platform::open::link(&begun.address)?;
                    Ok(begun)
                });
                view.set_lastfm_approving(begun.is_ok());
                view.set_problem(said(&begun).into());
                *waits.lock().unwrap_or_else(PoisonError::into_inner) = begun.ok();
            },
        );
    });

    let (on, waits) = (screen.clone(), pending);
    view.on_lastfm_finish(move || {
        let waits = waits.clone();
        on.away(
            move |online| {
                let waiting = waits.lock().unwrap_or_else(PoisonError::into_inner);
                let waiting = waiting.as_ref().context("Start again with Connect")?;
                let account = lastfm_finish(waiting)?;
                keep(online, (LASTFM, LASTFM_USER), &account, &account.user)?;
                Ok(account.user)
            },
            |app, finished| {
                let view = app.global::<Scrobbling>();
                view.set_problem(said(&finished).into());
                if let Ok(user) = finished {
                    view.set_lastfm_user(user.into());
                    view.set_lastfm_approving(false);
                }
            },
        );
    });

    let on = screen.clone();
    view.on_lastfm_forget(move || {
        forget(&on.online, (LASTFM, LASTFM_USER));
        let app = on.window.unwrap();
        let view = app.global::<Scrobbling>();
        view.set_lastfm_user("".into());
        view.set_lastfm_approving(false);
    });
}

fn resonance(app: &App, screen: &Screen) {
    let view = app.global::<Scrobbling>();
    let on = screen.clone();
    view.on_resonance_connect(move |server, user, key| {
        on.away(
            move |online| {
                let account = Resonance::connect(&server, &user, &key)?;
                keep(online, (RESONANCE, RESONANCE_USER), &account, &account.user)?;
                Ok(account.user)
            },
            |app, connected| {
                let view = app.global::<Scrobbling>();
                view.set_problem(said(&connected).into());
                if let Ok(user) = connected {
                    view.set_resonance_user(user.into());
                }
            },
        );
    });
    let on = screen.clone();
    view.on_resonance_forget(move || {
        forget(&on.online, (RESONANCE, RESONANCE_USER));
        let app = on.window.unwrap();
        app.global::<Scrobbling>().set_resonance_user("".into());
    });
}

/// What went wrong, or "" when nothing did.
fn said<T>(result: &Result<T>) -> String {
    result
        .as_ref()
        .err()
        .map_or_else(String::new, |problem| format!("{problem:#}"))
}
