//! The "…" menu of a song, next to its button.

mod account;
mod extras;
mod pages;
mod playing;
mod rows;

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

pub use account::{rate, remove};
pub use extras::{Back, Playlists};
pub use pages::{album as open_album, artist as open_artist};
pub use playing::leave_full_screen;

use ciel_core::model::Track;
use ciel_runtime::{own_library, player::local};
use dioxus::prelude::*;

use super::popover::{MenuSeparator, Popover};
use crate::{panel::LyricsChoices, state::use_runtime};

#[derive(Clone, PartialEq)]
pub struct Open {
    pub track: Track,
    /// Which corner meets the button that opened it.
    pub place: &'static str,
    /// Counts the openings, so each starts on its first page.
    pub nth: u32,
}

/// The menu that is open, if one is.
#[derive(Clone, Copy)]
pub struct Menu(pub Signal<Option<Open>>);

impl Menu {
    /// Opens a song's menu below the button `event` pressed, or at the pointer.
    pub fn show(self, track: Track, event: &MouseEvent) {
        self.open(track, event, "below-end");
    }

    /// The same from the player, at the bottom of the window.
    pub fn show_above(self, track: Track, event: &MouseEvent) {
        self.open(track, event, "above-end");
    }

    fn open(mut self, track: Track, event: &MouseEvent, place: &'static str) {
        static OPENINGS: AtomicU32 = AtomicU32::new(0);
        event.stop_propagation();
        event.prevent_default();
        let nth = OPENINGS.fetch_add(1, Relaxed);
        self.0.set(Some(Open { track, place, nth }));
    }
}

pub fn use_menu() -> Menu {
    use_context()
}

#[component]
pub fn MenuHost() -> Element {
    let menu = use_menu().0;
    rsx! {
        // A new one for each opening, so it starts on its first page.
        for open in menu() {
            Panel { key: "{open.nth}", open: open }
        }
    }
}

#[component]
fn Panel(open: Open) -> Element {
    let mut menu = use_menu().0;
    let runtime = use_runtime();
    let mut page = use_signal(|| Page::Main);
    let LyricsChoices(lyrics) = use_context();
    let Open { track, place, .. } = open;
    let youtube = local::is_youtube(&track.video_id);
    let signed = youtube && runtime.online().cookies().is_some();
    let rating = use_resource({
        let (runtime, id) = (runtime.clone(), track.video_id.clone());
        move || {
            let (online, id) = (runtime.online().clone(), id.clone());
            async move {
                if !signed {
                    let liked = own_library::read(&online).liked;
                    return liked.iter().any(|one| one.video_id == id).then_some(true);
                }
                let asked = tokio::task::spawn_blocking(move || online.youtube()?.like(&id));
                asked.await.ok()?.ok()?
            }
        }
    });
    let liked = rating() == Some(Some(true));
    // The player’s menu, over the song playing, has its settings too.
    let playing = place == "above-end";
    let offset = match lyrics.read().offset_ms {
        0.0 => String::new(),
        at => extras::offset_label(at),
    };
    let close = use_callback(move |()| menu.set(None));
    rsx! {
        Popover { place, label: track.title.clone(), width: "w-[252px]", onclose: move |()| close(()),
            if page() == Page::Playlists {
                extras::Back { onback: move |()| page.set(Page::Main) }
                extras::Playlists { tracks: vec![track.clone()], ondone: close }
            } else if page() == Page::Sleep {
                extras::SleepChoices { onback: move |()| page.set(Page::Main), ondone: close }
            } else if page() == Page::Offset {
                extras::OffsetChoices { onback: move |()| page.set(Page::Main) }
            } else {
                rows::Quick { track: track.clone(), signed, liked, onclose: close }
                if playing {
                    playing::Top { track: track.clone(), onclose: close }
                }
                rows::Actions {
                    track: track.clone(),
                    signed,
                    playing,
                    onpage: move |to| page.set(to),
                    onclose: close,
                }
                MenuSeparator {}
                rows::About { track: track.clone(), playing, onclose: close }
                if playing {
                    playing::Settings {
                        track: track.clone(),
                        offset,
                        onpage: move |to| page.set(to),
                        onclose: close,
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Main,
    Playlists,
    Sleep,
    Offset,
}
