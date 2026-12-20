//! Gets a song ready, away from the player's own thread.

use std::{fs::File, io, path::Path, sync::mpsc::Sender, thread};

use anyhow::{Context, Result};
use ciel_audio::{RemoteFile, Song, Voice};
use ciel_core::youtube::{Download, YouTube};

use super::{Order, local};
use crate::online::Online;

/// A song ready to be heard.
pub struct Loaded {
    pub song: Song,
    pub voice: Voice,
    pub seconds: f64,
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
    pub fn load(&mut self, id: &str, from: f64) -> u64 {
        self.ticket += 1;
        let (ticket, id) = (self.ticket, id.to_owned());
        // A song on this computer plays without asking anybody, even offline.
        if let Some(path) = local::place(&id) {
            let orders = self.orders.clone();
            thread::spawn(move || {
                let _ = orders.send(Order::Loaded(ticket, open_file(&path, from)));
            });
            return ticket;
        }
        self.ask(
            move |youtube| open(youtube, &id, from),
            move |song| Order::Loaded(ticket, song),
        );
        ticket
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

fn open(youtube: &YouTube, id: &str, from: f64) -> Result<Loaded> {
    let mut download = Download::start(youtube, id)?;
    let (bytes, seconds) = (download.stream.bytes, download.stream.seconds);
    let file = RemoteFile::new(bytes, move |start, end| {
        download.read(start, end).map_err(io::Error::other)
    });
    let (song, voice) = Song::open(file, from.min(seconds))?;
    Ok(Loaded {
        song,
        voice,
        seconds,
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
    Ok(Loaded {
        song,
        voice,
        seconds,
    })
}
