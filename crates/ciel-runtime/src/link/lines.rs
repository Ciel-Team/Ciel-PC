//! The lines Link holds open: one to each phone and TV, one to the relay, and the
//! Bluetooth service.

use std::{
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread,
    time::{Duration, Instant},
};

use ciel_core::{
    connect::discovery,
    link::{BLUETOOTH_SERVICE, SOCKET_SERVICE, auth, hex, http, random, relay, socket},
};
use ciel_platform::bluetooth;

use super::{Inner, RELAY_SECRET, State, lock, routes};

impl Inner {
    /// Bluetooth is for files and for pairing with no network, so only while one may happen.
    pub(super) fn open_bluetooth(self: &Arc<Self>, wanted: bool) {
        let open = lock(&self.state).bluetooth.is_some();
        if !wanted {
            // Taken out under the lock, and closed after the lock is let go.
            let _closed = lock(&self.state).bluetooth.take();
        } else if !open && bluetooth::SUPPORTED {
            let inner = Arc::downgrade(self);
            let listener = bluetooth::listen(BLUETOOTH_SERVICE, move |mut line| {
                http::serve_line(&mut line, routes::MOST, |request| match inner.upgrade() {
                    Some(inner) => inner.answer(&request, None),
                    None => (409, String::new()),
                });
            });
            match listener {
                Ok(listener) => lock(&self.state).bluetooth = Some(listener),
                Err(problem) => eprintln!("link: no Bluetooth: {problem:#}"),
            }
        }
    }

    /// The line to the relay, while it is switched on and someone is paired.
    pub(super) fn open_relay(self: &Arc<Self>, wanted: bool) {
        let mut state = lock(&self.state);
        if !wanted {
            if let Some(stop) = state.relay.take() {
                stop.store(true, Relaxed);
            }
        } else if state.relay.is_none() {
            let stop = Arc::new(AtomicBool::new(false));
            state.relay = Some(stop.clone());
            let inner = Arc::downgrade(self);
            thread::spawn(move || hold_relay(&inner, &stop));
        }
    }

    /// What proves to the relay that this computer's place on it is ours.
    fn relay_secret(&self) -> String {
        self.online.secret(RELAY_SECRET).unwrap_or_else(|| {
            let secret = hex(&random::<32>());
            if let Err(problem) = self.online.keep_secret(RELAY_SECRET, &secret) {
                eprintln!("link: couldn't keep the relay secret: {problem:#}");
            }
            secret
        })
    }

    /// Holds a line to each phone and TV whose address is known.
    pub(super) fn open_lines(self: &Arc<Self>) {
        let mut state = lock(&self.state);
        let State {
            devices, lines, up, ..
        } = &mut *state;
        lines.retain(|id, stop| {
            let held = devices.iter().any(|d| &d.id == id);
            if !held {
                stop.store(true, Relaxed);
                up.remove(id);
            }
            held
        });
        for device in devices.iter() {
            if device.kind == "desktop" || lines.contains_key(&device.id) {
                continue;
            }
            let stop = Arc::new(AtomicBool::new(false));
            lines.insert(device.id.clone(), stop.clone());
            let (inner, id) = (Arc::downgrade(self), device.id.clone());
            thread::spawn(move || hold(&inner, &id, &stop));
        }
    }
}

/// One device's line, held and re-opened until the device is forgotten.
fn hold(inner: &Weak<Inner>, id: &str, stop: &AtomicBool) {
    let mut wait = Duration::from_secs(5);
    while !stop.load(Relaxed) {
        let Some((device, me)) = inner
            .upgrade()
            .and_then(|inner| Some((inner.device(id)?, inner.me())))
        else {
            return;
        };
        let say = |up: bool| {
            if let Some(inner) = inner.upgrade() {
                {
                    let mut state = lock(&inner.state);
                    // A line that was dropped doesn't speak for the one that replaced it.
                    if stop.load(Relaxed) {
                        return;
                    }
                    state.up.insert(id.to_owned(), up);
                }
                inner.refresh();
            }
        };
        let mut reached = false;
        let _ = socket::hold(
            &device,
            &me,
            stop,
            || {
                reached = true;
                say(true);
            },
            |method, path, signature, body| match inner.upgrade() {
                Some(inner) => inner.answer(&asked(method, path, signature, body), None),
                None => (409, String::new()),
            },
        );
        say(false);
        if reached {
            wait = Duration::from_secs(5);
        } else if let Some(inner) = inner.upgrade() {
            // It may have a new address: the network says which.
            let found = discovery::browse_for(SOCKET_SERVICE, Duration::from_secs(1));
            let found = found
                .into_iter()
                .find(|found| found.id.as_deref() == Some(id));
            if let Some(host) = found.and_then(|found| found.host.parse().ok()) {
                inner.moved(id, host);
            }
        }
        pause(wait, stop);
        wait = (wait * 2).min(Duration::from_secs(60));
    }
}

/// The relay's line, held and re-opened until switched off.
fn hold_relay(inner: &Weak<Inner>, stop: &AtomicBool) {
    let mut wait = Duration::from_secs(5);
    while !stop.load(Relaxed) {
        let Some((id, secret)) = inner
            .upgrade()
            .map(|inner| (inner.me().id, inner.relay_secret()))
        else {
            return;
        };
        let mut reached = false;
        let held = relay::hold(
            &id,
            &secret,
            stop,
            || reached = true,
            |method, target, signature, body| match inner.upgrade() {
                Some(inner) => inner.answer_relayed(&asked(method, target, signature, body)),
                None => (409, String::new()),
            },
        );
        if let Err(problem) = held {
            eprintln!("link: no relay: {problem:#}");
        }
        if reached {
            wait = Duration::from_secs(5);
        }
        pause(wait, stop);
        wait = (wait * 2).min(Duration::from_secs(60));
    }
}

/// A request that arrived over a line, as the server would have read it.
fn asked(method: &str, target: &str, signature: Option<&str>, body: &[u8]) -> http::Request {
    let mut request = http::Request {
        method: method.to_owned(),
        target: target.to_owned(),
        body: body.to_vec(),
        ..http::Request::default()
    };
    if let Some(signature) = signature {
        let name = auth::HEADER.to_owned();
        request.headers.insert(name, signature.to_owned());
    }
    request
}

fn pause(wait: Duration, stop: &AtomicBool) {
    let until = Instant::now() + wait;
    while Instant::now() < until && !stop.load(Relaxed) {
        thread::sleep(Duration::from_millis(200));
    }
}
