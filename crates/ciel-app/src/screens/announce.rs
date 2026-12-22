//! A notification for each new song, while Ciel is out of sight and only if it was asked
//! for in Settings.

use std::{cell::RefCell, thread};

use ciel_platform::notify::notify;
use slint::{ComponentHandle, winit_030::WinitWindowAccessor};

use crate::{App, Preferences, online::Online, player::Now};

pub(super) fn heard(app: &App, online: &Online, now: &Now) {
    thread_local!(static LAST: RefCell<String> = RefCell::default());
    let Some(track) = &now.track else { return };
    if !now.playing || now.loading {
        return;
    }
    let new = LAST.with_borrow_mut(|last| {
        let new = *last != track.video_id;
        last.clone_from(&track.video_id);
        new
    });
    let looked_at = app.window().with_winit_window(|window| window.has_focus());
    let wanted = app.global::<Preferences>().get_announce_songs();
    if !new || !wanted || looked_at == Some(true) {
        return;
    }
    let (app_id, title, artist) = (online.app_id(), track.title.clone(), track.artist_line());
    thread::spawn(move || {
        if let Err(problem) = notify(&app_id, &title, &artist) {
            eprintln!("notification: {problem:#}");
        }
    });
}
