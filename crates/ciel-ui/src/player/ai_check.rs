//! While "Hide AI music" is on, skips AI music chosen by AutoPlay, by asking YouTube
//! whether the song is labelled as AI.

use std::{cell::RefCell, collections::HashSet, rc::Rc};

use ciel_core::{ai_music, choices};
use ciel_runtime::player::local;
use dioxus::prelude::*;

use crate::state::{Heard, use_runtime};

pub fn use_ai_check() {
    let runtime = use_runtime();
    let heard = use_context::<Heard>();
    let playing = use_memo(move || {
        let now = heard.now.read();
        now.track.clone().filter(|_| now.playing)
    });
    // Each song is asked about once.
    let asked = use_hook(Rc::<RefCell<HashSet<String>>>::default);
    use_effect(move || {
        let Some(track) = playing() else {
            return;
        };
        let (runtime, id) = (runtime.clone(), track.video_id.clone());
        let (names, album) = (track.artist_line(), track.album.as_ref());
        let album = album.map_or("", |album| &album.name);
        if ai_music::hidden(&id, &track.title, &names, &track.artists, album, false) {
            if runtime.playing_suggested(&id) {
                runtime.next();
            }
            return;
        }
        if !choices::on(&choices::HIDE_AI_MUSIC)
            || !local::is_youtube(&id)
            || !asked.borrow_mut().insert(id.clone())
        {
            return;
        }
        spawn(async move {
            let (online, about) = (runtime.online().clone(), id.clone());
            let labeled = tokio::task::spawn_blocking(move || online.youtube()?.labels_ai(&about));
            if matches!(labeled.await, Ok(Ok(true))) {
                if let Some(kept) = ai_music::mark_labeled(&id) {
                    runtime.online().keep(ai_music::KEY, kept);
                }
                if runtime.playing_suggested(&id) {
                    runtime.next();
                }
            }
        });
    });
}
