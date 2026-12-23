//! What a paired device can ask of this computer: the phone app's routes, plus pairing.

use std::{net::IpAddr, path::PathBuf, sync::Arc};

use ciel_core::{
    link::{self, Device, http, pair},
    model::Track,
    player::{Move, Repeat, Source, SourceKind},
};
use serde_json::{Value, json};

use super::{Inner, inbox, lock, wire};
use crate::{files, own_library};

/// The largest request taken: a file's piece, with room to spare.
pub const MOST: usize = 4_000_000;
/// How much of the queue a remote control is told.
const UP_NEXT: usize = 25;

type Answer = (u16, String);

fn ok() -> Answer {
    (200, "{}".to_owned())
}

fn no(status: u16, why: impl ToString) -> Answer {
    (status, why.to_string())
}

impl Inner {
    /// A call that came over the internet: remote control and library only, never pairing
    /// or files. `answer` still checks its signature.
    pub(super) fn answer_relayed(self: &Arc<Self>, request: &http::Request) -> Answer {
        match request.path() {
            "/now" | "/control" | "/play" | "/next" | "/queue" | "/library.json" | "/library" => {
                self.answer(request, None)
            }
            _ => no(403, "only on the same network"),
        }
    }

    /// `from` is the caller's address, when the call came over the network.
    pub(super) fn answer(
        self: &Arc<Self>,
        request: &http::Request,
        from: Option<IpAddr>,
    ) -> Answer {
        let path = request.path();
        let me = self.me();
        match path {
            "/hello" => return (200, pair::hello(&me)),
            "/pair/hello" | "/pair" => return self.answer_pairing(request, from),
            _ => {}
        }
        let signature = request.headers.get(link::auth::HEADER).map(String::as_str);
        let caller = {
            let mut state = lock(&self.state);
            let state = &mut *state;
            let devices = &state.devices;
            state.verifier.verify(
                &request.method,
                &request.target,
                signature,
                &request.body,
                |id| devices.iter().find(|d| d.id == id).map(|d| d.key.clone()),
            )
        };
        let Some(caller) = caller.and_then(|id| self.device(&id)) else {
            return no(401, "unknown");
        };
        if let Some(from) = from {
            self.moved(&caller.id, from);
        }
        let body = || serde_json::from_slice::<Value>(&request.body).unwrap_or_default();
        match path {
            "/now" => (200, self.now().to_string()),
            _ if self.party.borrow().code.is_some() => no(409, "in a Listen Together party"),
            "/control" => self.control(&body()),
            "/play" | "/next" | "/queue" => self.take_songs(path, &body()),
            "/library.json" if !lock(&self.view_settings).share => {
                no(403, "library sharing is off")
            }
            "/library.json" => (200, self.library()),
            "/library" => match self.merge(&String::from_utf8_lossy(&request.body)) {
                true => ok(),
                false => no(400, "bad library"),
            },
            "/files/start" | "/files/chunk" | "/files/finish" => self.file(path, &caller, &body()),
            _ => no(404, "not found"),
        }
    }

    fn answer_pairing(self: &Arc<Self>, request: &http::Request, from: Option<IpAddr>) -> Answer {
        let me = self.me();
        let Some(code) = lock(&self.state).code.clone() else {
            return no(409, "not pairing");
        };
        if request.path() == "/pair/hello" {
            return (200, pair::hello(&me));
        }
        let from = from.unwrap_or(IpAddr::from([0, 0, 0, 0]));
        let ours = lock(&self.state).server.as_ref().map_or(0, |s| s.port);
        let full = |id: &str| {
            let state = lock(&self.state);
            let held = state.devices.iter().any(|d| d.id == id);
            !held && state.devices.len() >= link::MAX_DEVICES
        };
        let (status, reply, device) = pair::answer(&me, &code, &request.body, from, ours, full);
        match device {
            Some(device) => self.keep_device(device),
            None if status == 403 => self.wrong_code(),
            None => {}
        }
        (status, reply)
    }

    /// What is playing here, as a remote control reads it.
    pub(super) fn now(&self) -> Value {
        let snapshot = self.heard.borrow().clone();
        let now = &snapshot.now;
        let position = self.player.clock.now().map(|(_, seconds, _)| seconds);
        let position = position.unwrap_or(f64::from(now.position));
        let after = snapshot.queue.iter().enumerate().skip(snapshot.at + 1);
        let up_next: Vec<Value> = after
            .take(UP_NEXT)
            .map(|(index, entry)| json!({ "index": index, "song": wire::song(&entry.track) }))
            .collect();
        let mut told = json!({
            "playing": now.playing,
            "position": (position * 1000.0) as u64,
            "duration": u64::from(now.duration) * 1000,
            "index": snapshot.at,
            "upNext": up_next,
            "liked": false,
            "shuffle": now.shuffle,
            "repeat": u8::from(now.repeat != Repeat::Off),
            "volume": if now.muted { 0.0 } else { now.volume },
            "style": "FLAGSHIP",
            "styles": [],
        });
        if let Some(track) = &now.track {
            told["song"] = wire::song(track);
        }
        told
    }

    fn control(&self, asked: &Value) -> Answer {
        let player = &self.player;
        let value = &asked["value"];
        match asked["action"].as_str().unwrap_or_default() {
            "play" => player.set_playing(true),
            "pause" => player.set_playing(false),
            "toggle" => player.play_pause(),
            "next" => player.edit(|queue, _| queue.next(false)),
            "previous" => player.edit(|queue, at| queue.back(at)),
            "seek" => player.seek(asked["position"].as_f64().unwrap_or_default() / 1000.0),
            "volume" => player.set_volume(value.as_f64().unwrap_or(1.0).clamp(0.0, 1.0)),
            "shuffle" => {
                let on = value.as_bool();
                player.edit(move |queue, _| {
                    if on != Some(queue.is_shuffled()) {
                        queue.toggle_shuffle();
                    }
                    Move::Stay
                });
            }
            "repeat" => {
                let repeat = match value.as_i64() {
                    Some(0) => Repeat::Off,
                    _ => Repeat::All,
                };
                player.edit(move |queue, _| {
                    queue.set_repeat(repeat);
                    Move::Stay
                });
            }
            _ => return no(400, "unknown action"),
        }
        ok()
    }

    /// "Play on" this computer, "Play next" and "Add to queue" from the other device.
    fn take_songs(&self, path: &str, asked: &Value) -> Answer {
        let sent = asked["songs"].as_array().map_or(&[][..], Vec::as_slice);
        let index = asked["index"].as_u64().unwrap_or_default() as usize;
        // The song asked for, counting only those that can be played here.
        let at = sent.iter().take(index).filter_map(wire::track).count();
        let tracks: Vec<Track> = sent.iter().filter_map(wire::track).collect();
        if tracks.is_empty() {
            return no(400, "no songs");
        }
        let source = Source {
            title: "From your other device".into(),
            kind: SourceKind::Other,
            id: None,
        };
        match path {
            "/play" => {
                let at = at.min(tracks.len() - 1);
                self.player
                    .edit(move |queue, _| queue.play_list(tracks, at, &source));
                let position = asked["position"].as_f64().unwrap_or_default() / 1000.0;
                if position > 0.0 {
                    self.player.seek(position);
                }
            }
            _ => {
                let next = path == "/next";
                self.player
                    .edit(move |queue, _| queue.add(tracks, Some(&source), next));
            }
        }
        ok()
    }

    pub(super) fn library(&self) -> String {
        let downloads: Vec<Track> = self.music.get().map_or_else(Vec::new, |root| {
            let songs = ciel_core::downloads::Downloads::at(root);
            let saved = files::downloaded(&songs);
            saved.into_iter().map(|saved| saved.track).collect()
        });
        wire::library(&own_library::read(&self.online), &downloads)
    }

    pub(super) fn merge(&self, theirs: &str) -> bool {
        let mut own = own_library::read(&self.online);
        let merged = wire::merge(&mut own, theirs);
        if merged {
            own_library::keep(&self.online, &own);
            self.publish(|view| view.library += 1);
        }
        merged
    }

    fn file(&self, path: &str, caller: &Device, asked: &Value) -> Answer {
        let Some(root) = self.music.get() else {
            return no(403, "no music folder");
        };
        if !lock(&self.view_settings).receive {
            return no(403, "file sharing is off");
        }
        let id = asked["id"].as_str().unwrap_or_default();
        let done = match path {
            "/files/start" => {
                let name = asked["name"].as_str().unwrap_or_default();
                let size = asked["size"].as_u64().unwrap_or_default();
                let folder: PathBuf = root.join(".incoming");
                let mut state = lock(&self.state);
                let started = state.inbox.start(folder, &caller.id, name, size);
                started.map(|id| json!({ "id": id }).to_string())
            }
            "/files/chunk" => {
                let index = asked["index"].as_u64().unwrap_or(u64::MAX);
                let data = asked["data"].as_str().unwrap_or_default();
                let mut state = lock(&self.state);
                let taken = state.inbox.chunk(id, &caller.id, &caller.key, index, data);
                taken.map(|()| "{}".to_owned())
            }
            _ => {
                let finished = lock(&self.state).inbox.finish(id, &caller.id);
                finished.and_then(|file| {
                    let imported = files::import(&self.online, root, std::slice::from_ref(&file));
                    inbox::clean(&file);
                    imported?;
                    self.publish(|view| view.received += 1);
                    Ok("{}".to_owned())
                })
            }
        };
        match done {
            Ok(reply) => (200, reply),
            Err(problem) => no(400, problem),
        }
    }
}
