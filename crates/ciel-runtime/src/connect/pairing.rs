//! Pairing a phone met on the network: its owner accepts the code there.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread,
    time::Duration,
};

use base64::{Engine, prelude::BASE64_STANDARD};
use ciel_core::connect::link::{Greeting, HandshakeError, greet};

use super::devices::{Devices, Paired, Pairing, lock};

impl Devices {
    /// Pairs with a phone met on the network.
    pub fn pair(&self, id: &str) {
        let mut book = lock(&self.book);
        let Some(live) = book.live.get(id).filter(|_| {
            !matches!(
                book.pairing.as_ref().map(|p| p.status),
                Some("connecting" | "waiting")
            )
        }) else {
            return;
        };
        let Some(found) = live.found.clone() else {
            return;
        };
        let name = live.name.clone().unwrap_or_else(|| "Phone".into());
        book.pairing = Some(Pairing {
            id: id.into(),
            name,
            status: "connecting",
            ..Pairing::default()
        });
        let cancel = Arc::new(AtomicBool::new(false));
        book.cancel = cancel.clone();
        drop(book);
        (self.changed)();
        let devices = self.clone();
        let id = id.to_owned();
        thread::spawn(move || {
            let shown = devices.clone();
            let paired = greet(
                &found.host,
                found.port,
                &devices.own(),
                Duration::from_secs(3),
            )
            .and_then(|greeting: Greeting| {
                let hello = greeting.hello.clone();
                let showing = shown.clone();
                let code = move |code: String| {
                    if let Some(pairing) = &mut lock(&showing.book).pairing {
                        (pairing.code, pairing.status) = (code, "waiting");
                    }
                    (showing.changed)();
                };
                greeting
                    .pair(&devices.own(), code)
                    .map(|(link, key)| (hello, link, key))
            });
            // shortcut: Cancel hides the code at once but the phone's question stays
            // until it times out; close the socket from here if that confuses people.
            if cancel.load(Relaxed) {
                return;
            }
            let status = match paired {
                Ok((hello, link, key)) => {
                    let mut book = lock(&devices.book);
                    book.paired.retain(|p| p.id != hello.id);
                    book.paired.push(Paired {
                        id: hello.id.clone(),
                        name: hello.name.clone(),
                        platform: hello.platform.clone(),
                        form: hello.form.clone(),
                        key: BASE64_STANDARD.encode(key),
                        paired_at: chrono::Utc::now().timestamp_millis(),
                        host: Some(found.host.clone()),
                        port: Some(found.port),
                        link: None,
                    });
                    let paired = book.paired.clone();
                    drop(book);
                    devices.save_phones(&paired);
                    devices.attach(&hello.id, link, &found);
                    Ok(())
                }
                Err(problem) => Err(problem),
            };
            if let Some(pairing) = lock(&devices.book).pairing.as_mut().filter(|p| p.id == id) {
                match status {
                    Ok(()) => pairing.status = "paired",
                    Err(HandshakeError::Declined) => pairing.status = "declined",
                    Err(problem) => {
                        (pairing.status, pairing.message) = ("failed", problem.to_string())
                    }
                }
            }
            (devices.changed)();
        });
    }

    pub fn cancel_pairing(&self) {
        let mut book = lock(&self.book);
        book.cancel.store(true, Relaxed);
        book.pairing = None;
        drop(book);
        (self.changed)();
    }
}
