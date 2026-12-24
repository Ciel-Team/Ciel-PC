//! Handles a phone's playback controls while its music plays here.

use ciel_core::{
    connect::protocol::Control,
    player::{Move, Repeat},
};

use super::session::{Session, lock};

impl Session {
    pub(super) fn take_on(&self, from: &str) -> bool {
        let mut inner = lock(&self.inner);
        // A phone following this computer's own music sends controls without ever having
        // sent a queue: it becomes the remote, unless another device already has that part.
        let free = inner.serving_for.is_none() && inner.remote.is_none();
        if free {
            (inner.serving_for, inner.force) = (Some(from.to_owned()), true);
        }
        free
    }

    pub(super) fn obey(&self, control: Control) {
        let player = &self.player;
        match control.action.as_str() {
            "play" => player.set_playing(true),
            "pause" | "stop" => player.set_playing(false),
            "seek" => player.seek(control.position_ms.unwrap_or_default() as f64 / 1000.0),
            "next" => player.edit(|queue, _| queue.next(false)),
            "previous" => player.edit(|queue, at| queue.back(at)),
            "jump" => {
                let inner = lock(&self.inner);
                let wanted = control
                    .index
                    .and_then(|i| inner.positions.get(i.max(0) as usize).copied());
                let id = control.id.unwrap_or_default();
                let hit = wanted
                    .filter(|&i| inner.entries.get(i).is_some_and(|e| e.track.video_id == id));
                let at = hit.or_else(|| inner.entries.iter().position(|e| e.track.video_id == id));
                drop(inner);
                if let Some(at) = at {
                    player.edit(move |queue, _| queue.jump(at));
                }
            }
            "volume" => player.set_volume(control.volume.unwrap_or(1.0)),
            "karaoke" => {
                if let Some(level) = control.karaoke_level {
                    player.set_karaoke_level(level);
                }
                if let Some(on) = control.karaoke {
                    player.set_karaoke(on);
                }
            }
            "repeat" => {
                let repeat = match control.repeat.as_deref() {
                    Some("all") => Repeat::All,
                    Some("one") => Repeat::One,
                    _ => Repeat::Off,
                };
                player.edit(move |queue, _| {
                    queue.set_repeat(repeat);
                    Move::Stay
                });
            }
            "shuffle" => {
                let on = control.shuffle.unwrap_or_default();
                player.edit(move |queue, _| {
                    if queue.is_shuffled() != on {
                        queue.toggle_shuffle();
                    }
                    Move::Stay
                });
            }
            "autoplay" => {
                let on = control.autoplay.unwrap_or_default();
                player.edit(move |queue, _| {
                    queue.set_autoplay(on);
                    Move::Stay
                });
            }
            _ => {}
        }
        lock(&self.inner).force = true;
    }
}
