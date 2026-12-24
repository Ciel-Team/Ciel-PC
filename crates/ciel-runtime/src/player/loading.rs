//! Gets a song ready, away from the player's own thread.

use std::{fs::File, io, path::Path, sync::mpsc::Sender, thread};

use anyhow::{Context, Result, anyhow};
use ciel_audio::{RemoteFile, Song, Voice};
use ciel_core::{
    addons,
    model::Track,
    spotify,
    youtube::{Download, YouTube},
};

use super::{Order, local, tracklog};

mod takeover;
use crate::online::Online;
pub use takeover::look_again;

/// A song ready to be heard.
pub struct Loaded {
    pub song: Song,
    pub voice: Voice,
    pub seconds: f64,
    /// What is heard, for Stats for Nerds.
    pub about: String,
}

pub struct Loader {
    online: Online,
    orders: Sender<Order>,
    ticket: u64,
}

impl Loader {
    pub fn new(online: Online, orders: Sender<Order>) -> Self {
        Self {
            online,
            orders,
            ticket: 0,
        }
    }

    /// Answers with `Order::Loaded` and the ticket returned here.
    pub fn load(&mut self, track: &Track, from: f64) -> u64 {
        self.ticket += 1;
        let (ticket, id) = (self.ticket, track.video_id.clone());
        tracklog::note(&id, 'I', format_args!("Loading from {from:.1}s"));
        // A song on this computer plays without asking anybody, even offline.
        if let Some(path) = local::place(&id) {
            let orders = self.orders.clone();
            thread::spawn(move || {
                let song = heard(&id, open_file(&path, from));
                let _ = orders.send(Order::Loaded(ticket, song));
            });
            return ticket;
        }
        if addons::parts(&id).is_some() {
            let (orders, online) = (self.orders.clone(), self.online.clone());
            thread::spawn(move || {
                let song = heard(&id, open_addon(&online, &id, from));
                let _ = orders.send(Order::Loaded(ticket, song));
            });
            return ticket;
        }
        let (online, orders, track) = (self.online.clone(), self.orders.clone(), track.clone());
        thread::spawn(move || match track.video_id.starts_with(spotify::MARK) {
            true => open_spotify(&online, &orders, ticket, &track, from),
            false => takeover::youtube_or_addon(&online, &orders, ticket, &track, from),
        });
        ticket
    }

    /// Looks a Spotify song up ahead of its turn, so that it can be blended into or sent to
    /// a phone. `Order::Matched` brings the answer.
    pub fn match_spotify(&self, track: &Track) {
        if !track.video_id.starts_with(spotify::MARK) {
            return;
        }
        let (online, orders, track) = (self.online.clone(), self.orders.clone(), track.clone());
        thread::spawn(move || {
            let song = crate::spotify::find(&online, &track)
                .inspect_err(|problem| eprintln!("spotify: {problem:#}"))
                .ok()
                .flatten();
            let _ = orders.send(Order::Matched(track.video_id, song.map(Box::new)));
        });
    }

    /// Asks YouTube something, and gives the answer to the player as an order.
    pub fn ask<T: 'static>(
        &self,
        question: impl FnOnce(&YouTube) -> Result<T> + Send + 'static,
        order: impl FnOnce(Result<T>) -> Order + Send + 'static,
    ) {
        let (online, orders) = (self.online.clone(), self.orders.clone());
        thread::spawn(move || {
            let answer = online.youtube().and_then(|youtube| question(&youtube));
            let _ = orders.send(order(answer));
        });
    }
}

/// Finds a Spotify song on YouTube Music, tells the queue, and opens it.
fn open_spotify(online: &Online, orders: &Sender<Order>, ticket: u64, wanted: &Track, from: f64) {
    let problem = match crate::spotify::find(online, wanted) {
        Ok(Some(song)) => {
            let found = Some(Box::new(song.clone()));
            let _ = orders.send(Order::Matched(wanted.video_id.clone(), found));
            return takeover::youtube_or_addon(online, orders, ticket, &song, from);
        }
        Ok(None) => anyhow!("This song isn’t on YouTube Music"),
        Err(problem) => problem.context("YouTube Music isn’t answering searches. Try again later"),
    };
    let _ = orders.send(Order::Loaded(ticket, heard(&wanted.video_id, Err(problem))));
}

/// Notes how a song's loading went, for its Copy log.
fn heard(id: &str, loaded: Result<Loaded>) -> Result<Loaded> {
    match &loaded {
        Ok(song) => tracklog::note(id, 'I', format_args!("Stream: {}", song.about)),
        Err(problem) => tracklog::note(id, 'E', format_args!("{problem:#}")),
    }
    loaded
}

/// Gets a song ready on this thread, from wherever it is: for the Replay story's clips.
pub fn open_now(online: &Online, id: &str, from: f64) -> Result<Loaded> {
    if let Some(path) = local::place(id) {
        return open_file(&path, from);
    }
    if addons::parts(id).is_some() {
        return open_addon(online, id, from);
    }
    // The same copy the player plays, so anything read from it lines up.
    if let Some(key) = online.takeover(id).and_then(|_| online.taken(id)) {
        return open_addon(online, &key, from);
    }
    youtube(online, id, from)
}

fn youtube(online: &Online, id: &str, from: f64) -> Result<Loaded> {
    open(&online.youtube()?, id, from)
}

fn open(youtube: &YouTube, id: &str, from: f64) -> Result<Loaded> {
    // "Prefer Music Only": a music video plays its audio-only song instead.
    use ciel_core::choices::{IN_PARTY, PREFER_MUSIC_ONLY, on};
    let song_of_video = match on(&PREFER_MUSIC_ONLY) && !on(&IN_PARTY) {
        true => youtube.song_of_video(id).unwrap_or_default(),
        false => None,
    };
    let mut download = Download::start(youtube, song_of_video.as_deref().unwrap_or(id))?;
    let about = download.stream.about.clone();
    let (bytes, seconds) = (download.stream.bytes, download.stream.seconds);
    let file = RemoteFile::new(bytes, move |start, end| {
        download.read(start, end).map_err(io::Error::other)
    });
    let (song, voice) = Song::open(file, from.min(seconds))?;
    Ok(Loaded {
        song,
        voice,
        seconds,
        about,
    })
}

/// The add-on says how long a song is when it is found, so the file isn't asked.
fn open_addon(online: &Online, id: &str, from: f64) -> Result<Loaded> {
    let own = addons::parts(id).map(|(addon, _)| addon);
    let mut known = online.addons().into_iter();
    let addon = known.find(|addon| Some(&*addon.id) == own);
    let addon = addon.context("This song’s addon was removed")?;
    let file = online.servers.open(&addon, id)?;
    open_copy(file, &addon.name(), from)
}

fn open_copy(mut file: addons::File, label: &str, from: f64) -> Result<Loaded> {
    file.ready()?;
    let source = RemoteFile::new(file.bytes, move |start, end| {
        file.read(start, end).map_err(io::Error::other)
    });
    let (song, voice) = Song::open(source, from)?;
    let about = about(song.format(), label);
    Ok(Loaded {
        song,
        voice,
        seconds: 0.0,
        about,
    })
}

fn open_file(path: &Path, from: f64) -> Result<Loaded> {
    let file = File::open(path).with_context(|| format!("{} is gone", path.display()))?;
    let seconds = ciel_audio::tags(path).map_or(0.0, |tags| tags.seconds);
    let from = if seconds > 0.0 {
        from.min(seconds)
    } else {
        from
    };
    let (song, voice) = Song::open(file, from)?;
    let about = about(song.format(), "Local Storage");
    Ok(Loaded {
        song,
        voice,
        seconds,
        about,
    })
}

/// A file's sound in the words YouTube's streams are described in, ending with where it came from.
fn about(format: &ciel_audio::Format, from: &str) -> String {
    let channels = match format.channels {
        1 => "Mono".to_owned(),
        2 => "Stereo".to_owned(),
        count => format!("{count} channels"),
    };
    [
        Some(format.codec.to_uppercase()),
        Some(format!("{} kHz", f64::from(format.rate) / 1000.0)),
        format.bits.map(|bits| format!("{bits}-bit")),
        Some(channels),
        Some(from.to_owned()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}
