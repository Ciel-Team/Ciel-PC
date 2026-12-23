//! The phone this computer is the remote of, as the player sees it.

use std::time::Duration;

use ciel_core::{
    connect::protocol::{ConnectTrack, Control, Load, Message, State},
    player::Source,
};

use super::{devices::Devices, session::lock};
use crate::player::Phone;

pub(super) struct Playing {
    pub(super) devices: Devices,
    pub(super) id: String,
    pub(super) source: Source,
}

impl Phone for Playing {
    fn source(&self) -> Source {
        self.source.clone()
    }

    fn heard(&self) -> Option<(State, Duration)> {
        let book = lock(&self.devices.book);
        let (state, at) = book.live.get(&self.id)?.state.as_ref()?;
        Some((state.clone(), at.elapsed()))
    }

    fn queue(&self) -> Option<(Vec<ConnectTrack>, i64)> {
        lock(&self.devices.book).live.get(&self.id)?.queue.clone()
    }

    fn control(&self, control: Control) {
        self.devices.send(&self.id, Message::Control(control));
    }

    fn load(&self, load: Load) {
        self.devices.send(&self.id, Message::Load(load));
    }
}
