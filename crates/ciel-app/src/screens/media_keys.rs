//! The media keys and the now-playing card on macOS and Linux; Windows' are `outside`'s.
//! Built everywhere so it is checked everywhere.

use std::cell::RefCell;

use ciel_platform::media::{Card, Media, Press};
use slint::ComponentHandle;

use crate::{App, Music};

/// What the card was last given, so it is only told what changed.
#[derive(Default)]
struct Kept {
    media: Option<Media>,
    song: (String, i32),
    state: (bool, i32),
}

thread_local!(static KEPT: RefCell<Kept> = RefCell::default());

pub(super) fn join(app: &App) {
    if cfg!(windows) {
        return;
    }
    let window = app.as_weak();
    let pressed = move |press| {
        let _ = window.upgrade_in_event_loop(move |app| obey(&app, press));
    };
    match Media::new(pressed) {
        Ok(media) => KEPT.with_borrow_mut(|kept| kept.media = Some(media)),
        Err(problem) => eprintln!("No media controls: {problem:#}"),
    }
}

/// Does what was pressed, with the window's own buttons.
fn obey(app: &App, press: Press) {
    let music = app.global::<Music>();
    let now = music.get_now();
    match press {
        Press::Play if !now.playing => music.invoke_play_pause(),
        Press::Pause if now.playing => music.invoke_play_pause(),
        Press::Play | Press::Pause => {}
        Press::Toggle => music.invoke_play_pause(),
        Press::Next => music.invoke_next(),
        Press::Previous => music.invoke_back(),
        Press::Seek(to) => music.invoke_seek(to as f32),
        Press::Skip(by) => music.invoke_seek((f64::from(now.position) + by).max(0.0) as f32),
        Press::Raise => super::come_forward(app),
        Press::Quit => {
            let _ = slint::quit_event_loop();
        }
    }
}

/// Called whenever the player says something new.
pub(super) fn tell(app: &App) {
    KEPT.with_borrow_mut(|kept| {
        let Some(media) = &mut kept.media else { return };
        let now = app.global::<Music>().get_now();
        let item = &now.item;
        let song = (item.id.to_string(), now.duration);
        if kept.song != song {
            media.song(&Card {
                title: &item.title,
                artist: &item.detail,
                album: &item.album,
                cover: Some(item.art.as_str()).filter(|art| art.starts_with("http")),
                seconds: now.duration.max(0) as u32,
            });
            kept.song = song;
            // A new card starts from nothing, so it is told where the song is again.
            kept.state = (false, -1);
        }
        let state = (now.playing, now.position);
        if kept.state != state {
            let playing = (!item.id.is_empty()).then_some(now.playing);
            media.state(playing, now.position.max(0) as u32);
            kept.state = state;
        }
    });
}
