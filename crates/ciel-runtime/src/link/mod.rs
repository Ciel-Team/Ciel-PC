//! Ciel Link: pairs this computer with Ciel on Android and Android TV. They can control
//! it, browse its library and send it audio files if allowed; it can control them and
//! send them files. Everything goes directly between devices (network or Bluetooth),
//! except that, if switched on, they may control it from elsewhere through ciel.party.

mod actions;
mod bond;
#[cfg(test)]
mod bond_tests;
mod inbox;
mod lines;
mod outbox;
mod routes;
#[cfg(test)]
mod tests;
mod view;
mod wire;

use std::{
    collections::HashMap,
    net::IpAddr,
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

use ciel_core::{
    link::{Device, LINK_PORT, Me, PAIR_PORT, auth, hex, http, pair, random},
    party,
};
use ciel_platform::bluetooth;
use serde_json::{Value, json};
use tokio::sync::watch;

pub use self::{
    actions::Nearby,
    view::{Paired, Playing, Sending, Showing, View},
};
use crate::{Snapshot, connect::Connect, online::Online, player::Player};

const ID: &str = "linkId";
const DEVICES: &str = "linkDevices";
const RECEIVE: &str = "linkReceive";
const SHARE: &str = "linkShare";
const RELAY: &str = "linkRelay";
const RELAY_SECRET: &str = "linkRelaySecret";

#[derive(Default)]
struct Settings {
    receive: bool,
    share: bool,
    relay: bool,
}

#[derive(Default)]
struct State {
    id: String,
    devices: Vec<Device>,
    code: Option<String>,
    wrong: u32,
    server: Option<http::Server>,
    /// On the port a typed address assumes, while a code is shown.
    pairing: Option<http::Server>,
    lines: HashMap<String, Arc<AtomicBool>>,
    /// Stops the line to the relay, while one is held.
    relay: Option<Arc<AtomicBool>>,
    up: HashMap<String, bool>,
    bluetooth: Option<bluetooth::Listener>,
    verifier: auth::Verifier,
    inbox: inbox::Inbox,
    playing: HashMap<String, Playing>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Inner {
    online: Online,
    player: Arc<Player>,
    heard: watch::Receiver<Snapshot>,
    party: watch::Receiver<party::State>,
    connect: Connect,
    music: OnceLock<PathBuf>,
    view_settings: Mutex<Settings>,
    state: Mutex<State>,
    view: watch::Sender<View>,
}

#[derive(Clone)]
pub struct Link(Arc<Inner>);

impl Link {
    pub(crate) fn new(
        online: &Online,
        player: &Arc<Player>,
        heard: watch::Receiver<Snapshot>,
        party: watch::Receiver<party::State>,
        connect: Connect,
    ) -> Self {
        let on = |key| online.store().settings.get(key) == Some(&Value::Bool(true));
        let settings = Settings {
            receive: on(RECEIVE),
            share: on(SHARE),
            relay: on(RELAY),
        };
        let held = online.secret(DEVICES);
        let id = online.store().settings.get(ID).cloned();
        let id = id.and_then(|id| id.as_str().map(str::to_owned));
        let state = State {
            id: id.unwrap_or_else(|| {
                let id = hex(&random::<16>());
                online.keep(ID, json!(id));
                id
            }),
            devices: held
                .and_then(|held| serde_json::from_str(&held).ok())
                .unwrap_or_default(),
            ..State::default()
        };
        let inner = Arc::new(Inner {
            online: online.clone(),
            player: player.clone(),
            heard,
            party,
            connect,
            music: OnceLock::new(),
            view_settings: Mutex::new(settings),
            state: Mutex::new(state),
            view: watch::Sender::new(View::default()),
        });
        let bonded = bond::Bonded(Arc::downgrade(&inner));
        inner.connect.bind(Box::new(bonded));
        inner.open();
        Self(inner)
    }

    /// Where the music folder is, for downloads to share and files to arrive in.
    pub(crate) fn keep_music_in(&self, root: PathBuf) {
        let _ = self.0.music.set(root);
    }

    pub fn watch(&self) -> watch::Receiver<View> {
        self.0.view.subscribe()
    }

    pub fn view(&self) -> View {
        self.0.view.borrow().clone()
    }
}

impl Inner {
    fn me(&self) -> Me {
        let name = self.connect.name();
        Me {
            id: lock(&self.state).id.clone(),
            name: if name.is_empty() {
                "Computer".into()
            } else {
                name
            },
            connect: Some(self.connect.peer()),
        }
    }

    fn device(&self, id: &str) -> Option<Device> {
        lock(&self.state)
            .devices
            .iter()
            .find(|d| d.id == id)
            .cloned()
    }

    fn publish(&self, change: impl FnOnce(&mut View)) {
        self.view.send_modify(change);
    }

    /// Says anew who is paired, how, and what they play.
    fn refresh(&self) {
        let devices = {
            let state = lock(&self.state);
            let shown = |d: &Device| Paired {
                id: d.id.clone(),
                name: d.name.clone(),
                kind: d.kind.clone(),
                connected: state.up.get(&d.id) == Some(&true),
                playing: state.playing.get(&d.id).cloned(),
            };
            state.devices.iter().map(shown).collect()
        };
        let (receive, share, relay) = {
            let settings = lock(&self.view_settings);
            (settings.receive, settings.share, settings.relay)
        };
        self.publish(|view| {
            view.devices = devices;
            (view.receive, view.share, view.relay) = (receive, share, relay);
        });
    }

    fn save(&self) {
        let devices = lock(&self.state).devices.clone();
        let text = match devices.is_empty() {
            true => String::new(),
            false => json!(devices).to_string(),
        };
        if let Err(problem) = self.online.keep_secret(DEVICES, &text) {
            eprintln!("link: couldn't keep the paired devices: {problem:#}");
        }
    }

    /// The port other devices call, starting the server if it isn't up.
    fn serve(self: &Arc<Self>) -> Option<u16> {
        if let Some(server) = &lock(&self.state).server {
            return Some(server.port);
        }
        let server = self.server(LINK_PORT)?;
        let port = server.port;
        lock(&self.state).server = Some(server);
        Some(port)
    }

    fn server(self: &Arc<Self>, port: u16) -> Option<http::Server> {
        let inner = Arc::downgrade(self);
        let answer = move |request, from| match inner.upgrade() {
            Some(inner) => inner.answer(&request, Some(from)),
            None => (409, String::new()),
        };
        http::Server::start(port, routes::MOST, answer)
            .inspect_err(|problem| eprintln!("link: {problem:#}"))
            .ok()
    }

    /// Makes what is listening match who is paired and what is allowed.
    fn open(self: &Arc<Self>) {
        let (receive, relay) = {
            let settings = lock(&self.view_settings);
            (settings.receive, settings.relay)
        };
        let (wanted, showing) = {
            let state = lock(&self.state);
            (!state.devices.is_empty(), state.code.is_some())
        };
        if wanted || showing || receive {
            self.serve();
        }
        // Drop these outside the lock: stopping a server waits for its thread, which may
        // need the lock.
        let mut closed = Vec::new();
        {
            let mut state = lock(&self.state);
            if !(wanted || showing || receive) {
                closed.extend(state.server.take());
            }
            if !showing {
                closed.extend(state.pairing.take());
            }
        }
        drop(closed);
        if showing && lock(&self.state).pairing.is_none() {
            let server = self.server(PAIR_PORT);
            lock(&self.state).pairing = server;
        }
        self.open_bluetooth(receive || showing);
        self.open_lines();
        self.open_relay(relay && wanted);
        self.refresh();
    }

    /// A device that called from a new address is reached there from now on.
    fn moved(&self, id: &str, from: IpAddr) {
        let host = from.to_string();
        let changed = {
            let mut state = lock(&self.state);
            let device = state.devices.iter_mut().find(|d| d.id == id);
            device.is_some_and(|d| {
                let changed = d.host.as_deref() != Some(&host);
                d.host = Some(host);
                changed
            })
        };
        if changed {
            self.save();
        }
    }

    fn keep_device(self: &Arc<Self>, device: Device) {
        // A code pairs one device.
        {
            let mut state = lock(&self.state);
            (state.code, state.wrong) = (None, 0);
        }
        self.publish(|view| view.pairing = None);
        // A phone is paired with Connect by the same code.
        if device.kind == "phone" {
            self.connect.remember(&device);
        }
        self.hold(device);
    }

    /// Keeps a device, in place of what was kept under its id.
    fn hold(self: &Arc<Self>, device: Device) {
        {
            let mut state = lock(&self.state);
            if let Some(stop) = state.lines.remove(&device.id) {
                stop.store(true, Relaxed);
                state.up.remove(&device.id);
            }
            state.devices.retain(|d| d.id != device.id);
            state.devices.push(device);
        }
        self.save();
        self.open();
    }

    fn unlink(self: &Arc<Self>, id: &str) {
        {
            let mut state = lock(&self.state);
            state.devices.retain(|d| d.id != id);
            state.playing.remove(id);
        }
        self.save();
        self.open();
    }

    fn wrong_code(&self) {
        let fresh = {
            let mut state = lock(&self.state);
            state.wrong += 1;
            let fresh = state.wrong >= 5;
            if fresh {
                (state.code, state.wrong) = (Some(pair::new_code()), 0);
            }
            state.code.clone().filter(|_| fresh)
        };
        if let Some(code) = fresh {
            self.publish(|view| {
                if let Some(showing) = &mut view.pairing {
                    showing.link = showing.link.replace(&showing.code, &code);
                    showing.code = code;
                }
            });
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        let state = self.state.get_mut().unwrap_or_else(PoisonError::into_inner);
        for stop in state.lines.values().chain(&state.relay) {
            stop.store(true, Relaxed);
        }
    }
}
