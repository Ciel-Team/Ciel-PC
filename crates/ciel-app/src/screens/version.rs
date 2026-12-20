//! Whether the song playing is a music video, and switching between the two.

use std::thread;

use slint::ComponentHandle;

use super::{Screen, tell};
use crate::{App, Music, online::Online, player::local::is_youtube};

pub fn join(app: &App, screen: &Screen) {
    let screen = screen.clone();
    app.global::<Music>().on_convert(move || {
        let app = screen.window.unwrap();
        let music = app.global::<Music>();
        let id = music.get_now().item.id.to_string();
        let Some(track) = screen.songs.get(&id) else {
            return;
        };
        music.set_converting(true);
        let player = screen.player.clone();
        screen.ask(
            move |youtube| youtube.other_version(&track),
            move |app, found| {
                let music = app.global::<Music>();
                // Another song may have started meanwhile.
                if music.get_now().item.id != id {
                    return;
                }
                music.set_converting(false);
                match found {
                    Ok(Some(version)) => player.swap(id, version),
                    Ok(None) => music.set_only_version(true),
                    Err(problem) => tell(app, Err(problem)),
                }
            },
        );
    });
}

/// A new song: no video until YouTube says it is one.
pub(super) fn show(app: &App, online: &Online, id: String) {
    let music = app.global::<Music>();
    music.set_version("".into());
    music.set_only_version(false);
    music.set_converting(false);
    if music.get_show_video() {
        music.invoke_toggle_video();
    }
    if !is_youtube(&id) {
        return;
    }
    let (window, online) = (app.as_weak(), online.clone());
    thread::spawn(move || {
        let asked = online.youtube().and_then(|youtube| youtube.is_video(&id));
        let is_video = asked.unwrap_or_else(|problem| {
            eprintln!("song or video: {problem:#}");
            false
        });
        let _ = window.upgrade_in_event_loop(move |app| {
            let music = app.global::<Music>();
            if music.get_now().item.id == id {
                music.set_version(if is_video { "video" } else { "song" }.into());
            }
        });
    });
}
