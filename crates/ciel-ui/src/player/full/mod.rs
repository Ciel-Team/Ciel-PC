//! The full-screen player: large cover over a blurred copy, controls below, lyrics or
//! queue beside.

mod art;
mod best;
mod column;
mod controls;
mod details;
mod layout;
mod morph;
mod pull;
mod top;

use ciel_core::pictures::sized;
use dioxus::prelude::*;
use std::time::Duration;

use self::{art::Backdrop, column::Column, layout::Layout, top::Top};
use super::{
    lcd::use_art,
    video::{Surface, Video},
};
use crate::i18n::tr;
use crate::{
    look::Looks,
    nav::use_nav,
    panel::{Lyrics, Panels, Side, UpNext},
    state::Heard,
};

pub use morph::SCRIPT;

/// How long the pointer rests before a playing music video hides its controls.
const IDLE: Duration = Duration::from_secs(3);
/// How long the lyrics or Up Next take to ease away.
const EASE: Duration = Duration::from_millis(500);

/// The player stays briefly after closing while it shrinks away.
#[component]
pub fn FullScreen() -> Element {
    let panels = use_context::<Panels>();
    let look = use_context::<Looks>().0;
    let full = (panels.full)();
    let mut shown = use_signal(|| full);
    use_effect(move || {
        if (panels.full)() {
            shown.set(true);
        } else if *shown.peek() {
            let wait = if look.peek().reduce_motion { 16 } else { 430 };
            spawn(async move {
                tokio::time::sleep(Duration::from_millis(wait)).await;
                if !*panels.full.peek() {
                    shown.set(false);
                }
            });
        }
    });
    match full || shown() {
        true => rsx! { Stage { closing: !full } },
        false => rsx! {},
    }
}

#[component]
fn Stage(closing: bool) -> Element {
    let panels = use_context::<Panels>();
    let heard = use_context::<Heard>();
    let look = use_context::<Looks>().0;
    let videos = use_context::<Video>();
    let cover = use_art();
    // The song whose video was asked for; other songs start on the cover.
    let watched = use_signal(|| None::<String>);
    let (idle, wake) = use_resting();
    pull::use_pull_down();
    use_leave();
    let side = (panels.side)();
    let panel = use_lingering(panels);
    let leaving = side.is_none().then_some("true");
    let now = heard.now.read().clone();
    let Some(track) = now.track else {
        return rsx! {};
    };
    let picture = videos.of(&track.video_id);
    let video = picture.is_some() && watched.read().as_ref() == Some(&track.video_id);
    let glassy = look.read().full_screen == "glassy";
    let layout = Layout::new(video, side, now.playing, idle(), glassy);
    rsx! {
        div { class: "ciel-full-dim pointer-events-none fixed inset-0 z-[calc(var(--z-contextual-menus)-3)] bg-black opacity-0 transition-opacity duration-150 delay-350", "aria-hidden": "true" }
        div { class: "ciel-full-player fixed inset-0 z-[calc(var(--z-contextual-menus)-2)] isolate overflow-hidden text-primary [contain:strict] [transform:translate3d(0,0,0)]",
            role: "dialog",
            "aria-modal": "true",
            "aria-label": tr("Now Playing"),
            tabindex: "-1",
            // Keys, Escape among them, reach the app only while focus is inside it.
            onmounted: move |event| async move {
                let _ = event.set_focus(true).await;
            },
            "data-full-screen": "true",
            "data-closing": closing.then_some("true"),
            class: if closing { "pointer-events-none" },
            class: if layout.resting { "cursor-none" },
            "data-idle": (now.playing && idle()).then_some("true"),
            onpointermove: move |_| wake.call(()),
            onpointerdown: move |_| wake.call(()),
            onkeydown: move |_| wake.call(()),
            Behind { theater: layout.theater, song: track.video_id.clone(), cover: cover(), thumbnail: track.thumbnail.clone() }
            Top { layout: layout.clone(), picture: picture.clone() }
            div { class: layout.body(),
                "data-lyrics": layout.two_columns().then_some("true"),
                Column { layout: layout.clone(), track: track.clone(), playing: now.playing,
                    film: picture.as_ref().map(|_| watched),
                }
                if panel == Some(Side::Lyrics) && !video {
                    section { class: "flex min-h-0 self-stretch [contain:layout_style] md:pl-6", "aria-label": tr("Lyrics"),
                        "data-fs-side": "true",
                        "data-leaving": leaving,
                        Lyrics { full: true }
                    }
                }
                if panel == Some(Side::UpNext) {
                    section { class: "flex min-h-0 flex-col self-stretch [contain:layout_style] [mask-image:linear-gradient(180deg,#000_calc(100%-80px),transparent)]",
                        "aria-label": tr("Up Next"),
                        "data-fs-side": "true",
                        "data-leaving": leaving,
                        UpNext {}
                    }
                }
            }
            // The lyrics on frosted glass over the right of a playing video.
            if layout.video_lyrics() {
                aside { class: "absolute inset-y-0 right-0 z-2 flex w-[340px] animate-slide-in flex-col border-l border-white/14 bg-[#121216]/60 shadow-[-12px_0_40px_rgba(0,0,0,0.45)] [backdrop-filter:saturate(2)_blur(28px)] will-change-transform [contain:layout_style] max-sm:w-full",
                    "data-fs-column": "true",
                    "aria-label": tr("Lyrics"),
                    Lyrics {}
                }
            }
        }
    }
}

/// Whether the pointer has been still for a while, and what resets that.
fn use_resting() -> (Signal<bool>, Callback<()>) {
    let mut idle = use_signal(|| false);
    let mut stirred = use_signal(|| 0_u32);
    let wake = use_callback(move |()| {
        idle.set(false);
        stirred += 1;
        let asked = *stirred.peek();
        spawn(async move {
            tokio::time::sleep(IDLE).await;
            if *stirred.peek() == asked {
                idle.set(true);
            }
        });
    });
    use_hook(move || wake.call(()));
    (idle, wake)
}

/// The side panel to draw: still the last one for a moment after it is closed.
fn use_lingering(panels: Panels) -> Option<Side> {
    let mut last = use_signal(|| None);
    use_effect(move || match (panels.side)() {
        Some(side) => last.set(Some(side)),
        None if last.peek().is_some() => {
            spawn(async move {
                tokio::time::sleep(EASE).await;
                if panels.side.peek().is_none() {
                    last.set(None);
                }
            });
        }
        None => {}
    });
    (panels.side)().or(last())
}

/// Closes the player when there is nothing to show or it is in the way.
fn use_leave() {
    let mut panels = use_context::<Panels>();
    let heard = use_context::<Heard>();
    let nav = use_nav();
    // A title, artist or album link opened a page: close the player so it shows.
    let opened = use_hook(|| nav.here());
    use_effect(move || {
        if nav.here() != opened {
            panels.full.set(false);
        }
    });
    // Nothing left to show once the queue ends.
    use_effect(move || {
        if heard.now.read().track.is_none() {
            panels.full.set(false);
        }
    });
}

/// The blurred cover behind everything, or the video filling the window.
#[component]
fn Behind(
    theater: bool,
    song: String,
    cover: Option<String>,
    thumbnail: Option<String>,
) -> Element {
    let fallback = thumbnail.filter(|one| Some(one) != cover.as_ref() && one.starts_with("http"));
    let backdrop: Vec<String> = [cover, fallback]
        .into_iter()
        .flatten()
        .flat_map(|url| [sized(&url, 544), url])
        .collect();
    rsx! {
        div { class: "absolute inset-0 -z-1 bg-[#121212]",
            if !theater {
                for sources in [backdrop] {
                    Backdrop { key: "{sources.first().cloned().unwrap_or_default()}", sources }
                }
            }
        }
        if theater {
            div { class: "pointer-events-none absolute inset-0 animate-fade-in bg-black",
                Surface { id: song, class: "block size-full object-contain" }
            }
        }
    }
}
