//! A phone's session once the handshake is done: what it says is kept, and when it
//! hangs up it is looked for again.

use std::{
    sync::mpsc::channel,
    thread,
    time::{Duration, Instant},
};

use ciel_core::connect::{discovery::Found, link::Link, protocol::Message};

use super::devices::{Devices, lock};

impl Devices {
    pub(super) fn attach(&self, id: &str, link: Link, found: &Found) {
        let (out, outgoing) = channel();
        // Sent after the encrypted Ready, which both ways of connecting have sent by now.
        if let Some(hello) = self.greeting_for(id) {
            let _ = out.send(hello);
        }
        {
            let mut book = lock(&self.book);
            let name = link.peer.name.clone();
            if let Some(phone) = book.paired.iter_mut().find(|p| p.id == id)
                && (phone.host.as_ref() != Some(&found.host)
                    || phone.port != Some(found.port)
                    || phone.name != name)
            {
                (phone.host, phone.port, phone.name) =
                    (Some(found.host.clone()), Some(found.port), name.clone());
                let paired = book.paired.clone();
                self.save_phones(&paired);
            }
            let live = book.live.entry(id.to_owned()).or_default();
            (live.out, live.name, live.found) = (Some(out), Some(name), Some(found.clone()));
        }
        (self.changed)();
        let (devices, id) = (self.clone(), id.to_owned());
        thread::spawn(move || {
            let heard = lock(&devices.heard).clone();
            link.run(&outgoing, |message| {
                devices.note(&id, &message);
                if let Some(heard) = &heard {
                    heard(&id, message);
                }
            });
            if let Some(live) = lock(&devices.book).live.get_mut(&id) {
                (live.out, live.state, live.queue) = (None, None, None);
            }
            (devices.changed)();
            thread::sleep(Duration::from_secs(2));
            if devices.enabled() {
                devices.scan();
            }
        });
    }

    /// Keeps what a phone says it plays, and its new name.
    pub(super) fn note(&self, id: &str, message: &Message) {
        let mut book = lock(&self.book);
        match message {
            Message::State(state) => {
                book.live.entry(id.into()).or_default().state =
                    Some((state.clone(), Instant::now()))
            }
            Message::Queue { tracks, index } => {
                book.live.entry(id.into()).or_default().queue = Some((tracks.clone(), *index))
            }
            Message::Device { name } => {
                book.live.entry(id.into()).or_default().name = Some(name.clone());
                if let Some(phone) = book.paired.iter_mut().find(|p| p.id == id) {
                    phone.name = name.clone();
                    let paired = book.paired.clone();
                    self.save_phones(&paired);
                }
            }
            _ => return,
        }
        drop(book);
        if !matches!(message, Message::State(_) | Message::Queue { .. }) {
            (self.changed)();
        }
    }
}
