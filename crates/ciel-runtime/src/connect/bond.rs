//! One pairing for both Ciel Connect and Ciel Link: whichever way a phone pairs, the
//! other key is derived from it.

use std::{thread, time::Duration};

use base64::{Engine, prelude::BASE64_STANDARD};
use ciel_core::{
    connect::protocol::{DEFAULT_PORT, Message},
    link::{self, Device as Linked},
};

use super::devices::{Devices, Paired, lock};

/// How long a phone that just paired over Link has to keep the key before a "who are you?"
/// counts as it having forgotten this computer.
pub(super) const SETTLING_MS: i64 = 30_000;

/// Ciel Link's side of a pairing. Set by Link.
pub(crate) trait Bond: Send + Sync {
    /// Who this computer is to Link, for a phone paired here.
    fn hello(&self) -> Option<Message>;
    /// The phone as Link is to know it.
    fn keep(&self, phone: Linked);
    /// Link's half of a pairing that is gone.
    fn release(&self, id: &str);
}

impl Devices {
    /// A phone that paired over Link is paired here too.
    pub(super) fn remember(&self, phone: &Linked) {
        let Some(peer) = &phone.connect else {
            return;
        };
        let mut book = lock(&self.book);
        book.paired
            .retain(|p| p.id != peer.id && p.link.as_ref() != Some(&phone.id));
        book.paired.push(Paired {
            id: peer.id.clone(),
            name: peer.name.clone(),
            platform: peer.platform.clone(),
            form: peer.form.clone(),
            key: BASE64_STANDARD.encode(link::connect_key(&phone.key)),
            paired_at: chrono::Utc::now().timestamp_millis(),
            host: phone.host.clone(),
            port: Some(DEFAULT_PORT),
            link: Some(phone.id.clone()),
        });
        let paired = book.paired.clone();
        drop(book);
        self.save_phones(&paired);
        (self.changed)();
        let devices = self.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(1));
            if devices.enabled() {
                devices.scan();
            }
        });
    }

    /// What a phone paired here is told, while it has no Link half.
    pub(super) fn greeting_for(&self, id: &str) -> Option<Message> {
        let book = lock(&self.book);
        let lacking = book.paired.iter().any(|p| p.id == id && p.link.is_none());
        drop(book);
        self.bond.get().filter(|_| lacking)?.hello()
    }

    /// The phone said who it is to Link: it is kept there, with a key made from this one.
    pub(super) fn bonded(&self, id: &str, link_id: &str, name: &str, port: u16) {
        let Some(bond) = self.bond.get() else {
            return;
        };
        let mut book = lock(&self.book);
        let Some(phone) = book
            .paired
            .iter_mut()
            .find(|p| p.id == id && p.link.is_none())
        else {
            return;
        };
        phone.link = Some(link_id.to_owned());
        let device = Linked {
            id: link_id.to_owned(),
            name: name.to_owned(),
            key: link::link_key(&phone.key),
            kind: "phone".into(),
            host: phone.host.clone(),
            port,
            connect: None,
        };
        let paired = book.paired.clone();
        drop(book);
        self.save_phones(&paired);
        bond.keep(device);
        (self.changed)();
    }

    pub(super) fn release(&self, link: Option<String>) {
        if let (Some(bond), Some(link)) = (self.bond.get(), link) {
            bond.release(&link);
        }
    }
}
