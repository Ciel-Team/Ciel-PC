//! What the window asks of Link. Calls to another device block, so run them off the
//! window's thread.

use std::{path::PathBuf, time::Duration};

use anyhow::{Context, Result, bail};
use ciel_core::{
    connect::discovery,
    link::{self, PAIR_PORT, PAIRING_SERVICE, local_address, pair},
    model::Track,
};
use serde_json::{Value, json};

use super::{Link, Playing, RECEIVE, RELAY, SHARE, Sending, Showing, lock, outbox, wire};

const WAIT: Duration = Duration::from_secs(6);
/// A handoff waits for the other device to load the songs.
const HANDOFF: Duration = Duration::from_secs(35);
/// How much of the queue goes with a handoff, before and after the song playing.
const BEFORE: usize = 50;
const AFTER: usize = 200;

/// A device showing its code, found on this network.
#[derive(Clone, Debug, PartialEq)]
pub struct Nearby {
    pub name: String,
    /// `host:port`.
    pub address: String,
}

/// Keeps what goes in a link to what a link may hold.
fn encoded(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

impl Link {
    fn ask(&self, id: &str, path: &str, body: Option<&str>, wait: Duration) -> Result<String> {
        let device = self.0.device(id).context("That device isn't paired")?;
        link::call(&device, &self.0.me(), path, body, wait)
    }

    pub fn set_receive(&self, on: bool) {
        self.0.online.keep(RECEIVE, json!(on));
        lock(&self.0.view_settings).receive = on;
        self.0.open();
    }

    pub fn set_share(&self, on: bool) {
        self.0.online.keep(SHARE, json!(on));
        lock(&self.0.view_settings).share = on;
        self.0.refresh();
    }

    pub fn set_relay(&self, on: bool) {
        self.0.online.keep(RELAY, json!(on));
        lock(&self.0.view_settings).relay = on;
        self.0.open();
    }

    /// Shows a code for a phone to send back, until one does or `hide_code`.
    pub fn show_code(&self) -> Result<()> {
        let code = pair::new_code();
        {
            let mut state = lock(&self.0.state);
            (state.code, state.wrong) = (Some(code.clone()), 0);
        }
        self.0.open();
        let port = {
            let state = lock(&self.0.state);
            let server = state.pairing.as_ref().or(state.server.as_ref());
            server.map(|server| server.port)
        };
        let port = port.context("Couldn’t listen for your phone")?;
        // With no network the code has no address, and the phone uses Bluetooth.
        let host = local_address();
        let at = host.map_or_else(String::new, |host| format!("h={host}&"));
        let name = encoded(&self.0.me().name);
        let showing = Showing {
            address: host.map_or_else(String::new, |host| format!("{host}:{port}")),
            link: format!("https://ciel.party/pair?{at}p={port}&c={code}&n={name}"),
            code,
        };
        self.0.publish(|view| view.pairing = Some(showing));
        Ok(())
    }

    pub fn hide_code(&self) {
        lock(&self.0.state).code = None;
        self.0.publish(|view| view.pairing = None);
        self.0.open();
    }

    /// The devices showing a code on this network right now.
    pub fn nearby(&self) -> Vec<Nearby> {
        let me = self.0.me().id;
        discovery::browse_for(PAIRING_SERVICE, Duration::from_millis(1500))
            .into_iter()
            .filter(|found| found.id.as_deref() != Some(&me))
            .map(|found| Nearby {
                name: found.name.unwrap_or_else(|| "Device".into()),
                address: format!("{}:{}", found.host, found.port),
            })
            .collect()
    }

    /// Pairs with a device showing `code` at `address` (`host` or `host:port`). Its name.
    pub fn pair(&self, address: &str, code: &str) -> Result<String> {
        let address = address.trim();
        let (host, port) = match address.rsplit_once(':') {
            Some((host, port)) => (host, port.parse().context("That port isn’t a number")?),
            None => (address, PAIR_PORT),
        };
        let code = code.trim();
        if host.is_empty() || code.len() != 6 {
            bail!("Enter the address and the six-digit code the other screen shows.");
        }
        let ours = self.0.serve().context("Couldn’t listen for your devices")?;
        let paired = pair::pair_with(&self.0.me(), host, port, code, ours);
        let name = paired.map(|device| {
            let name = device.name.clone();
            self.0.keep_device(device);
            name
        });
        if name.is_err() {
            self.0.open();
        }
        name
    }

    /// Forgets a device; it can no longer call this computer.
    pub fn remove(&self, id: &str) {
        self.0.unlink(id);
    }

    /// Asks a device what it is playing, for the next view.
    pub fn look(&self, id: &str) -> Result<()> {
        let told = self.ask(id, "/now", None, WAIT);
        let playing = told.as_ref().ok().and_then(|told| {
            let told: Value = serde_json::from_str(told).ok()?;
            let song = &told["song"];
            let artists = song["artists"].as_array().into_iter().flatten();
            let artists: Vec<&str> = artists.filter_map(|a| a["name"].as_str()).collect();
            Some(Playing {
                title: song["title"].as_str()?.to_owned(),
                artist: artists.join(", "),
                playing: told["playing"] == true,
            })
        });
        {
            let mut state = lock(&self.0.state);
            match playing {
                Some(playing) => state.playing.insert(id.to_owned(), playing),
                None => state.playing.remove(id),
            };
        }
        self.0.refresh();
        told.map(|_| ())
    }

    /// `play`, `pause`, `toggle`, `next` or `previous` on a device.
    pub fn control(&self, id: &str, action: &str) -> Result<()> {
        let body = json!({ "action": action }).to_string();
        self.ask(id, "/control", Some(&body), WAIT)?;
        self.look(id)
    }

    /// Moves what is playing here to a device, queue and place in the song included.
    pub fn play_on(&self, id: &str) -> Result<()> {
        let snapshot = self.0.heard.borrow().clone();
        let from = snapshot.at.saturating_sub(BEFORE);
        let around = snapshot.queue.iter().skip(from).take(BEFORE + AFTER);
        let portable = |track: &Track| ciel_core::connect::protocol::is_portable(&track.video_id);
        let tracks: Vec<&Track> = around.map(|entry| &entry.track).collect();
        let current = tracks.get(snapshot.at - from);
        if !current.is_some_and(|track| portable(track)) {
            bail!("Play a song from YouTube Music first: files stay on this computer.");
        }
        let index = tracks
            .iter()
            .take(snapshot.at - from)
            .filter(|track| portable(track))
            .count();
        let songs: Vec<Value> = tracks
            .into_iter()
            .filter(|track| portable(track))
            .map(wire::song)
            .collect();
        let position = self
            .0
            .player
            .clock
            .now()
            .map_or(0.0, |(_, seconds, _)| seconds);
        let body = json!({
            "songs": songs,
            "index": index,
            "position": (position * 1000.0) as u64,
            "handoff": true,
        });
        self.ask(id, "/play", Some(&body.to_string()), HANDOFF)?;
        self.0.player.set_playing(false);
        self.look(id)
    }

    /// Adds each side's library to the other's.
    pub fn sync(&self, id: &str) -> Result<()> {
        let theirs = self.ask(id, "/library.json", None, HANDOFF);
        // Ours still goes over when theirs may not be read.
        let ours = self.0.library();
        self.ask(id, "/library", Some(&ours), HANDOFF)?;
        if !self.0.merge(&theirs?) {
            bail!("That device sent a library this computer can't read");
        }
        Ok(())
    }

    /// Sends audio files to a device, over the network or Bluetooth.
    pub fn send(&self, id: &str, files: &[PathBuf]) -> Result<usize> {
        let device = self.0.device(id).context("That device isn't paired")?;
        if self.0.view.borrow().sending.is_some() {
            bail!("Wait for the files being sent now");
        }
        let say = |name: &str, percent: u8| {
            let sending = Sending {
                to: device.name.clone(),
                name: name.to_owned(),
                percent,
            };
            self.0.publish(|view| view.sending = Some(sending));
        };
        say("", 0);
        let sent = outbox::send(&self.0.me(), &device, files, say);
        self.0.publish(|view| view.sending = None);
        sent
    }
}
