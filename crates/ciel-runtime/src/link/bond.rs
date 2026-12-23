//! What Connect needs from Link, so one pairing serves both.

use std::sync::Weak;

use ciel_core::{connect::protocol::Message, link::Device};

use super::Inner;
use crate::connect::Bond;

pub(super) struct Bonded(pub(super) Weak<Inner>);

impl Bond for Bonded {
    fn hello(&self) -> Option<Message> {
        let inner = self.0.upgrade()?;
        let port = inner.serve()?;
        let me = inner.me();
        Some(Message::Link {
            id: me.id,
            name: me.name,
            port,
        })
    }

    fn keep(&self, phone: Device) {
        if let Some(inner) = self.0.upgrade() {
            inner.hold(phone);
        }
    }

    fn release(&self, id: &str) {
        if let Some(inner) = self.0.upgrade() {
            inner.unlink(id);
        }
    }
}
