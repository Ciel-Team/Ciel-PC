//! The player's main column: cover or video, song name and controls.

use ciel_core::model::Track;
use dioxus::prelude::*;

use super::{
    art::Cover,
    best::BestPart,
    controls::{Film, Scrubber, Transport},
    details::Names,
    layout::Layout,
};
use crate::i18n::{fill, tr};
use crate::{
    icons::Icon,
    look::Looks,
    player::{buttons::Favorite, lcd::use_art, video::Surface},
    state::use_runtime,
    ui::{
        menu::use_menu,
        motion::{Moving, Of},
    },
};

const MOVING: &str = "absolute inset-0 size-full rounded-[inherit] object-cover opacity-0 transition-opacity duration-600 ease-in-out data-ready:opacity-100";

#[component]
pub(super) fn Column(
    layout: Layout,
    track: Track,
    playing: bool,
    /// The song whose video was asked for, when this one has a video.
    film: Option<Signal<Option<String>>>,
) -> Element {
    let columns = layout.two_columns();
    let width = match layout.theater {
        true => "w-[min(720px,100%)]",
        false => "w-(--art)",
    };
    let narrow_hidden = if columns { "max-md:hidden" } else { "" };
    let song = track.video_id.clone();
    rsx! {
        section { class: "flex min-w-0 flex-col {width}",
            class: if columns { "max-md:order-2 max-md:w-full" },
            "aria-label": tr("Player"),
            "data-fs-player": "true",
            div { class: "w-(--art) {narrow_hidden}", class: if layout.theater { "hidden" }, "data-fs-art-slot": "true",
                div { class: "origin-center", "data-fs-art-fly": "true",
                    Artwork { track: track.clone(), playing, video: layout.video, theater: layout.theater }
                }
            }
            div { class: "flex flex-col",
                Name { layout: layout.clone(), track }
                div { class: "mt-3.5", Scrubber {} }
                div { class: "mt-[clamp(8px,1.6vh,16px)] w-[clamp(312px,100%,380px)] self-center",
                    Transport { chrome: layout.chrome(),
                        if let Some(watched) = film {
                            Film { chrome: layout.chrome(), song, video: layout.video, watched }
                        }
                    }
                }
            }
        }
    }
}

/// The square cover, with Apple's moving one over it, or the music video.
#[component]
fn Artwork(track: Track, playing: bool, video: bool, theater: bool) -> Element {
    let cover = use_art()();
    let jumps = use_context::<Looks>().0.read().best_part && !theater;
    let paused = if playing { "" } else { "scale-92" };
    let shape = match video {
        true => "aspect-video overflow-hidden bg-black",
        false => "aspect-square",
    };
    rsx! {
        div { class: "relative w-(--art) rounded-[10px] shadow-[0_8px_32px_#00000040] transition-[scale] duration-450 ease-[cubic-bezier(.42,0,.58,1)] motion-reduce:transition-none {shape} {paused}",
            "data-full-art": "true",
            if let Some(address) = cover {
                for address in [address] {
                    Cover { key: "{address}", address }
                }
            } else {
                div { class: "grid size-full place-items-center rounded-[inherit] bg-joe text-tertiary",
                    Icon { name: "MusicNote", size: 96 }
                }
            }
            if !video {
                for song in [track.clone()] {
                    Moving { key: "{song.video_id}", of: Of::Song(Box::new(song)), class: MOVING, playing }
                }
            } else if !theater {
                Surface { id: track.video_id.clone(), class: "absolute inset-0 block size-full object-cover" }
            }
            if jumps {
                for song in [track.clone()] {
                    BestPart { key: "{song.video_id}", track: song }
                }
            }
        }
    }
}

/// The title and artists, with the favorite star and the menu beside them.
#[component]
fn Name(layout: Layout, track: Track) -> Element {
    let runtime = use_runtime();
    let menu = use_menu();
    let pill = layout.pill();
    // Local files can be starred in the local library; the account only takes YouTube
    // songs.
    let starred = runtime.online().cookies().is_none()
        || ciel_runtime::player::local::is_youtube(&track.video_id);
    rsx! {
        div { class: "flex items-center gap-3", class: if !layout.theater { "mt-[clamp(20px,3.2vh,32px)]" },
            class: if layout.two_columns() { "max-md:mt-0" },
            Names { track: track.clone() }
            if starred {
                Favorite { key: "{track.video_id}", track: track.clone(), class: pill }
            }
            button { class: pill, "aria-label": fill("More options for {title}", &[("title", &track.title)]), "aria-haspopup": "menu",
                onclick: move |event| menu.show_above(track.clone(), &event),
                Icon { name: "Ellipsis", size: 18 }
            }
        }
    }
}
