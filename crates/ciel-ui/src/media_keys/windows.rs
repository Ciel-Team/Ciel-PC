//! Windows media controls, shown next to the volume.

use ciel_platform::shell::{
    Press as Pressed,
    media::{Card, MediaKeys},
};
use ciel_runtime::player::Now;
use dioxus::desktop::tao::platform::windows::WindowExtWindows;
use tokio::sync::mpsc::UnboundedSender;

use super::Press;

pub struct Keys(Option<MediaKeys>);

impl Keys {
    pub fn new(say: UnboundedSender<Press>) -> Self {
        let window = dioxus::desktop::window().window.hwnd();
        let keys = MediaKeys::new(window, move |pressed| {
            let press = match pressed {
                Pressed::Play => Press::Play,
                Pressed::Pause => Press::Pause,
                Pressed::Next => Press::Next,
                Pressed::Previous => Press::Previous,
                Pressed::Seek(to) => Press::Seek(to),
                _ => return,
            };
            let _ = say.send(press);
        });
        Self(
            keys.inspect_err(|problem| eprintln!("No media controls: {problem:#}"))
                .ok(),
        )
    }

    pub fn show(&mut self, now: &Now, has_next: bool) {
        let Some(keys) = &mut self.0 else { return };
        let track = now.track.as_ref();
        let card = Card {
            title: track.map_or_else(String::new, |t| t.title.clone()),
            artist: track.map_or_else(String::new, |t| t.artist_line()),
            album: track
                .and_then(|t| t.album.as_ref())
                .map_or_else(String::new, |a| a.name.clone()),
            art: track.and_then(|t| t.thumbnail.clone()).unwrap_or_default(),
            playing: now.playing,
            has_next,
            position: i32::try_from(now.position).unwrap_or(0),
            duration: i32::try_from(now.duration).unwrap_or(0),
        };
        if let Err(problem) = keys.show(&card) {
            eprintln!("media controls: {problem:#}");
        }
    }
}
