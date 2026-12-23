//! Finds out whether the song playing is AI music, by asking YouTube for its label and
//! by listening to it. While "Hide AI music" is on, skips such songs chosen by AutoPlay.

use std::{cell::RefCell, collections::HashSet, rc::Rc, time::Duration};

use ciel_core::{ai_music, choices};
use ciel_runtime::{ai_sound, player::local};
use dioxus::prelude::*;

use crate::state::{Heard, SavedChanged, use_runtime};

pub fn use_ai_check() {
    let runtime = use_runtime();
    let heard = use_context::<Heard>();
    let mut changed = use_context::<SavedChanged>().0;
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
        let wanted = choices::on(&choices::HIDE_AI_MUSIC) || choices::on(&choices::MARK_AI_MUSIC);
        let file = local::place(&id).is_some();
        if !wanted || !(file || local::is_youtube(&id)) || !asked.borrow_mut().insert(id.clone()) {
            return;
        }
        let asked = asked.clone();
        spawn(async move {
            let mut found = false;
            if !file {
                let (online, about) = (runtime.online().clone(), id.clone());
                let labeled =
                    tokio::task::spawn_blocking(move || online.youtube()?.labels_ai(&about));
                if matches!(labeled.await, Ok(Ok(true))) {
                    found = true;
                    if let Some(kept) = ai_music::mark_labeled(&id) {
                        runtime.online().keep(ai_music::KEY, kept);
                    }
                }
            }
            if !found && ai_music::heard(&id).is_none() {
                // A song skipped straight past isn't worth fetching.
                tokio::time::sleep(Duration::from_secs(5)).await;
                if playing.peek().as_ref().is_none_or(|now| now.video_id != id) {
                    asked.borrow_mut().remove(&id);
                    return;
                }
                let (online, about) = (runtime.online().clone(), id.clone());
                let said =
                    tokio::task::spawn_blocking(move || ai_sound::sounds_ai(&online, &about));
                match said.await {
                    Ok(Ok(Some(ai))) => {
                        found = ai;
                        let kept = ai_music::mark_heard(&id, ai);
                        runtime.online().keep(ai_music::KEY, kept);
                    }
                    Ok(Err(problem)) => eprintln!("ai: {id} not listened to: {problem:#}"),
                    _ => {}
                }
            }
            if found {
                *changed.write() += 1;
                if choices::on(&choices::HIDE_AI_MUSIC) && runtime.playing_suggested(&id) {
                    runtime.next();
                }
            }
        });
    });
}
