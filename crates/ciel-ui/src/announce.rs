//! Shows a notification for each new song while Ciel is hidden, if turned on in Settings.

use std::thread;

use ciel_platform::notify::notify;
use dioxus::{desktop::window, prelude::*};
use serde_json::Value;

use crate::state::{Heard, use_runtime};

/// Version 2's name for the setting.
pub const ANNOUNCE: &str = "announceSongs";

pub fn use_announcements() {
    let runtime = use_runtime();
    let heard = use_context::<Heard>();
    let song = use_memo(move || {
        let now = heard.now.read();
        let track = now.track.as_ref().filter(|_| now.playing && !now.loading)?;
        Some((
            track.video_id.clone(),
            track.title.clone(),
            track.artist_line(),
        ))
    });
    let mut last = use_signal(String::new);
    use_effect(move || {
        let Some((id, title, artist)) = song() else {
            return;
        };
        if *last.peek() == id {
            return;
        }
        last.set(id);
        let online = runtime.online();
        let wanted = online
            .store()
            .settings
            .get(ANNOUNCE)
            .and_then(Value::as_bool);
        if wanted != Some(true) || window().window.is_focused() {
            return;
        }
        let app_id = online.app_id();
        thread::spawn(move || {
            if let Err(problem) = notify(&app_id, &title, &artist) {
                eprintln!("notification: {problem:#}");
            }
        });
    });
}
