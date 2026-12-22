//! Joins the window to the player and to YouTube Music.

mod account;
mod addons;
mod ai_models;
mod announce;
mod apple;
mod artist;
mod backup;
mod browse;
mod connect;
mod countries;
mod covers;
mod discord;
mod list_info;
mod lists;
mod lyrics;
mod media_keys;
mod mix;
mod mood_art;
mod moods;
#[cfg(any(windows, target_os = "macos"))]
mod motion;
mod music;
#[cfg(windows)]
mod outside;
mod pages;
mod party;
mod picks;
mod pipeline;
mod preferences;
mod radio;
mod replay;
mod replay_cards;
mod replay_story;
mod saved;
mod scrobbling;
mod search;
mod settings_search;
mod song;
mod sound;
mod spotify;
mod starter;
mod stations;
mod studio;
mod taste;
mod tint;
mod updates;
pub(crate) use updates::release_notes;
mod version;
#[cfg(any(windows, target_os = "macos"))]
mod video;
mod visual;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    thread,
};

use anyhow::Result;
use ciel_core::{
    model::{self, Kind, Track},
    youtube::YouTube,
};
use slint::{CloseRequestResponse, ComponentHandle, ModelRc, VecModel, Weak};

use crate::{App, Item, Toast, online::Online, player::Player};

/// What every button needs at hand.
#[derive(Clone)]
struct Screen {
    window: Weak<App>,
    online: Online,
    player: Arc<Player>,
    songs: Songs,
    extras: apple::Extras,
    profile: discord::Profile,
    saved: saved::Shelf,
    replay: replay::Replay,
    party: party::Party,
    connect: connect::Session,
}

/// Close the player at the end, so the place in the song is saved.
pub fn join(
    app: &App,
    online: &Online,
    downloads: ciel_core::downloads::Downloads,
) -> Result<(Arc<Player>, replay::Replay)> {
    let (songs, profile) = (Songs::default(), discord::Profile::default());
    let replay = replay::Replay::open(online.profile());
    let party = party::Party::new(app);
    let connecting: Arc<std::sync::OnceLock<connect::Session>> = Arc::default();
    let player = Arc::new(music::start(
        app,
        online,
        &songs,
        &profile,
        &replay,
        &party,
        &connecting,
    )?);
    party.run(player.clone());
    let connect = connect::start(app, online, &player);
    connecting.set(connect.clone()).ok();
    let screen = Screen {
        window: app.as_weak(),
        online: online.clone(),
        player: player.clone(),
        songs,
        extras: apple::Extras::default(),
        profile,
        saved: saved::Shelf::default(),
        replay: replay.clone(),
        party,
        connect,
    };
    music::join(app, &screen);
    pages::join(app, &screen);
    addons::join(app, &screen);
    account::join(app, &screen);
    taste::join(app, &screen);
    song::join(app, &screen);
    covers::join(app, &screen);
    version::join(app, &screen);
    lyrics::join(app, &screen);
    mix::join(app, &screen);
    apple::join(app, &screen);
    // It rests once the welcome is done, so starting it every time costs nothing.
    #[cfg(any(windows, target_os = "macos"))]
    motion::play_once(&screen, apple::Spot::Welcome);
    discord::join(app, &screen);
    saved::join(app, &screen, downloads);
    sound::join(app, &screen);
    spotify::join(app, &screen);
    mood_art::join(app);
    updates::join(app, &screen);
    replay::join(app, &screen);
    replay_story::join(app, &screen);
    party::join(app, &screen);
    connect::join(app, &screen);
    starter::join(app, &screen);
    ai_models::join(app, &screen);
    backup::join(app, &screen);
    studio::join(app, &screen);
    preferences::join(app, &screen);
    scrobbling::join(app, &screen);
    countries::join(app, &screen);
    settings_search::join(app);
    pipeline::join(app, &screen);
    #[cfg(any(windows, target_os = "macos"))]
    video::join(&screen);
    visual::join(app);
    media_keys::join(app);
    #[cfg(windows)]
    outside::join(app, &screen);
    Ok((player, replay))
}

/// Keeps everything outside the main window like it.
pub fn follow(app: &App) {
    #[cfg(windows)]
    outside::follow(app);
    media_keys::tell(app);
}

pub fn come_forward(app: &App) {
    #[cfg(windows)]
    outside::open(app);
    #[cfg(not(windows))]
    app.window().set_minimized(false);
}

pub fn open_mini(app: &App) {
    #[cfg(windows)]
    outside::open_mini(app);
    #[cfg(not(windows))]
    let _ = app;
}

/// The window is being closed, which needn't be the end.
pub fn closing(app: &App) -> CloseRequestResponse {
    #[cfg(windows)]
    return outside::closing(app);
    #[cfg(not(windows))]
    {
        let _ = (app, slint::quit_event_loop());
        CloseRequestResponse::HideWindow
    }
}

impl Screen {
    /// Asks YouTube away from the window, then hands the window the answer.
    fn ask<T: Send + 'static>(
        &self,
        question: impl FnOnce(&YouTube) -> Result<T> + Send + 'static,
        show: impl FnOnce(&App, Result<T>) + Send + 'static,
    ) {
        self.away(|online| question(&online.youtube()?), show);
    }

    /// Does something slow away from the window, then hands the window the answer.
    fn away<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Online) -> Result<T> + Send + 'static,
        show: impl FnOnce(&App, Result<T>) + Send + 'static,
    ) {
        let (window, online) = (self.window.clone(), self.online.clone());
        thread::spawn(move || {
            let answer = work(&online);
            let _ = window.upgrade_in_event_loop(move |app| show(&app, answer));
        });
    }
}

/// Says what went wrong, if anything did.
fn tell(app: &App, done: Result<()>) {
    if let Err(problem) = done {
        app.global::<Toast>()
            .invoke_say(format!("{problem:#}").into());
    }
}

/// Every song that has been on screen, so a button only needs its id.
/// shortcut: none are forgotten; 10,000 are a few megabytes, so trim it only past that.
#[derive(Clone, Default)]
struct Songs(Arc<Mutex<HashMap<String, Track>>>);

impl Songs {
    fn get(&self, id: &str) -> Option<Track> {
        let songs = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        songs.get(id).cloned()
    }

    fn know(&self, tracks: impl IntoIterator<Item = Track>) {
        let mut songs = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let tracks = tracks.into_iter();
        songs.extend(tracks.map(|track| (track.video_id.clone(), track)));
    }
}

fn song(track: &Track) -> Item {
    Item {
        kind: "song".into(),
        id: track.video_id.as_str().into(),
        title: track.title.as_str().into(),
        detail: track.artist_line().into(),
        album: track.album.as_ref().map_or("", |album| &album.name).into(),
        duration: track.duration_sec.map(clock).unwrap_or_default().into(),
        art: track.thumbnail.as_deref().unwrap_or_default().into(),
        explicit: track.explicit,
        removal: match (&track.removal, &track.history_token) {
            (Some(_), _) => "playlist",
            (_, Some(_)) => "history",
            _ => "",
        }
        .into(),
    }
}

fn card(item: &model::Item) -> Item {
    // As today's page addresses name them.
    let kind = match item.kind {
        Kind::Song | Kind::Episode => "song",
        Kind::Video => "video",
        Kind::Album => "album",
        Kind::Playlist => "playlist",
        Kind::Artist => "artist",
        Kind::Podcast | Kind::Unknown => "browse",
    };
    Item {
        kind: kind.into(),
        id: item.id.as_str().into(),
        title: item.title.as_str().into(),
        detail: item.subtitle.as_str().into(),
        album: item.album.as_ref().map_or("", |album| &album.name).into(),
        duration: item.duration_sec.map(clock).unwrap_or_default().into(),
        art: item.thumbnail.as_deref().unwrap_or_default().into(),
        explicit: item.explicit,
        ..Item::default()
    }
}

/// `None` for anything that opens a page instead of playing.
fn track(item: &model::Item) -> Option<Track> {
    matches!(item.kind, Kind::Song | Kind::Video | Kind::Episode).then(|| Track {
        video_id: item.id.clone(),
        title: item.title.clone(),
        artists: item.artists.clone(),
        album: item.album.clone(),
        duration_sec: item.duration_sec,
        explicit: item.explicit,
        thumbnail: item.thumbnail.clone(),
        ..Track::default()
    })
}

fn clock(seconds: f64) -> String {
    let seconds = seconds.round() as u64;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

fn list<T: Clone + 'static>(rows: impl IntoIterator<Item = T>) -> ModelRc<T> {
    ModelRc::new(rows.into_iter().collect::<VecModel<_>>())
}

#[cfg(test)]
mod tests {
    #[test]
    fn writes_times_like_a_clock() {
        for (seconds, shown) in [(0.0, "0:00"), (65.4, "1:05"), (3725.0, "1:02:05")] {
            assert_eq!(super::clock(seconds), shown);
        }
    }
}
