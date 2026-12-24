//! The cards used in shelves and grids.

use std::sync::Arc;

use ciel_core::{
    model::{Item, Kind, Layout, Track},
    player::Source,
};
use ciel_runtime::{Runtime, own_library};
use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::{
    actions,
    icons::Icon,
    nav::{Nav, use_nav},
    state::{Heard, use_runtime},
    ui::{
        art::{Art, TrackArt},
        controls::{AiBadge, ArtistLinks, ExplicitBadge},
        menu::use_menu,
    },
};

const LOCKUP: &str = "flex min-w-0 flex-col [contain:layout_style]";
const CAPTION: &str = "ciel-card-caption mt-2 flex min-w-0 flex-col gap-px";
const TITLE: &str =
    "ciel-card-title flex min-w-0 items-center type-callout [&>:first-child]:truncate";
const SUBTITLE: &str = "truncate type-callout text-secondary";
const OVERLAY: &str = "absolute inset-0 z-1 cursor-pointer rounded-[inherit]";
const PLATTER: &str = "pointer-events-auto absolute bottom-2.5 left-2.5 grid size-[30px] place-items-center rounded-full bg-thin-material text-white group-hover/art:[backdrop-filter:saturate(180%)_blur(16px)] group-focus-visible/art:[backdrop-filter:saturate(180%)_blur(16px)] hover:bg-key-bg";
const CARD_MORE: &str = "absolute top-2 right-2 z-3 grid size-7 place-items-center rounded-full bg-thin-material text-white opacity-0 transition-opacity duration-100 ease-in-out group-hover/art:opacity-100 group-hover/art:[backdrop-filter:saturate(180%)_blur(16px)] focus-visible:opacity-100 focus-visible:[backdrop-filter:saturate(180%)_blur(16px)] hover:bg-key-bg";
const ROW_MORE: &str = "grid size-7 place-items-center rounded-full opacity-0 transition-[opacity,color] duration-100 ease-in-out [color:var(--artist-icon,var(--systemPrimary))] group-hover/track:opacity-100 focus-visible:opacity-100 hover:bg-quinary";

/// Set around an add-on's row: picking a song plays the row from there, as the phone does.
#[derive(Clone)]
pub struct PlaysRow(pub Option<(Arc<Vec<Track>>, Source)>);

fn start(runtime: &Runtime, nav: Nav, row: &PlaysRow, item: &Item) {
    if let PlaysRow(Some((tracks, source))) = row
        && let Some(at) = tracks.iter().position(|t| t.video_id == item.id)
    {
        return runtime.play_list(tracks.to_vec(), at, source.clone());
    }
    actions::open(runtime, nav, item);
}

/// Animated bars over the playing cover, still when paused.
#[component]
pub fn PlayingIndicator(playing: bool, #[props(default)] class: &'static str) -> Element {
    rsx! {
        span {
            class: "inline-grid size-6 place-items-center rounded-[6px] bg-[rgb(0_0_0/0.52)] text-white {class}",
            role: "img",
            "aria-label": tr("Now playing"),
            span {
                class: "ciel-bars inline-flex h-[14px] w-[13px] items-end gap-[2px]",
                "data-playing": playing.then_some("true"),
                "aria-hidden": "true",
                for bar in 0..3 {
                    span { key: "{bar}", class: "h-full w-[3px] origin-bottom rounded-[1.5px] bg-current" }
                }
            }
        }
    }
}

/// The song being heard, and whether it sounds, when it is `id`.
fn current(heard: Heard, id: &str) -> Option<bool> {
    let now = heard.now.read();
    let track = now.track.as_ref()?;
    (track.video_id == id).then_some(now.playing || now.loading)
}

fn playable(item: &Item) -> bool {
    matches!(item.kind, Kind::Song | Kind::Video | Kind::Episode)
}

/// Artist names as links where YouTube links them, else the given subtitle.
#[component]
fn Byline(item: Item) -> Element {
    let linked = item.artists.iter().any(|a| a.id.is_some());
    if !linked || matches!(item.kind, Kind::Album | Kind::Playlist) {
        return rsx! { "{item.subtitle}" };
    }
    rsx! { ArtistLinks { artists: item.artists } }
}

/// The artwork with its hover scrim, opening the item or playing it.
#[component]
fn LockupArtwork(item: Item, width: u32, aspect: f64) -> Element {
    let runtime = use_runtime();
    let nav = use_nav();
    let menu = use_menu();
    let heard = use_context::<Heard>();
    let heard_here = current(heard, &item.id);
    let plays = playable(&item);
    let indicator = if plays {
        "pointer-events-none absolute bottom-2.5 left-2.5 z-1 group-hover/art:invisible"
    } else {
        "pointer-events-none absolute bottom-2.5 left-2.5 z-1"
    };
    let opened = actions::page_of(&item);
    let row = try_use_context::<PlaysRow>().unwrap_or(PlaysRow(None));
    let [open, platter] = [(); 2].map(|()| (runtime.clone(), item.clone(), row.clone()));
    let track = item.track();
    rsx! {
        div { class: "group/art relative rounded-artwork-md",
            Art { src: item.thumbnail.clone(), width, aspect }
            if let Some(playing) = heard_here {
                PlayingIndicator { playing, class: indicator }
            }
            if let Some(route) = opened {
                a {
                    class: OVERLAY,
                    tabindex: "0",
                    "aria-label": "{item.title}",
                    onclick: move |_| nav.go(route.clone()),
                }
            } else {
                button {
                    class: OVERLAY,
                    "aria-label": fill("Play {title}", &[("title", &item.title)]),
                    onclick: move |_| start(&open.0, nav, &open.2, &open.1),
                }
            }
            div { class: "pointer-events-none absolute inset-0 z-2 rounded-[inherit] bg-lockup-hover opacity-0 transition-opacity duration-100 ease-in-out group-focus-visible/art:opacity-100 group-hover/art:opacity-100",
                if plays {
                    button {
                        class: PLATTER,
                        "aria-label": fill("Play {title}", &[("title", &item.title)]),
                        onclick: move |event: MouseEvent| {
                            event.stop_propagation();
                            start(&platter.0, nav, &platter.2, &platter.1);
                        },
                        Icon { name: "PlayFill", size: 16 }
                    }
                }
            }
            if let Some(track) = track.filter(|_| plays) {
                button {
                    class: CARD_MORE,
                    "aria-label": fill("More options for {title}", &[("title", &track.title)]),
                    onclick: move |event: MouseEvent| {
                        event.stop_propagation();
                        menu.show(track.clone(), &event);
                    },
                    Icon { name: "Ellipsis", size: 18 }
                }
            }
        }
    }
}

/// A square cover with its name across the bottom.
#[component]
pub fn Tile(item: Item) -> Element {
    let runtime = use_runtime();
    let nav = use_nav();
    let menu = use_menu();
    let heard = use_context::<Heard>();
    let heard_here = current(heard, &item.id);
    let asked = item.track();
    let opened = item.clone();
    rsx! {
        button {
            class: "speed-tile",
            "aria-label": "{item.title}",
            oncontextmenu: move |event: MouseEvent| {
                if let Some(track) = asked.clone() {
                    event.prevent_default();
                    menu.show(track, &event);
                }
            },
            onclick: move |_| actions::open(&runtime, nav, &opened),
            Art { src: item.thumbnail.clone(), width: 140, radius: "10px" }
            span { "{item.title}" }
            if let Some(playing) = heard_here {
                PlayingIndicator { playing, class: "pointer-events-none absolute top-2 left-2" }
            }
        }
    }
}

/// A cover with its name under it: square, round or wide.
#[component]
pub fn Card(item: Item, layout: Layout) -> Element {
    let runtime = use_runtime();
    let mut item = item;
    if item.kind == Kind::Playlist
        && let Some(look) = own_library::look(runtime.online(), &item.id)
    {
        look.dress_card(&mut item);
    }
    let nav = use_nav();
    let menu = use_menu();
    let asked = item.track();
    let context = move |event: MouseEvent| {
        if let Some(track) = asked.clone() {
            event.prevent_default();
            menu.show(track, &event);
        }
    };
    let route = actions::page_of(&item);
    let linked = route;
    if layout == Layout::Circle {
        return rsx! {
            a {
                class: "group/circle flex min-w-0 cursor-pointer flex-col items-center gap-2.5 [contain:layout_style]",
                tabindex: "0",
                oncontextmenu: context,
                onclick: move |_| {
                    if let Some(route) = linked.clone() {
                        nav.go(route);
                    }
                },
                Art { src: item.thumbnail.clone(), width: 280, radius: "50%" }
                span { class: "max-w-full truncate text-center type-body group-hover/circle:underline",
                    "{item.title}"
                }
            }
        };
    }
    let video = layout == Layout::Video;
    let (width, aspect) = if video { (300, 16.0 / 9.0) } else { (280, 1.0) };
    rsx! {
        div { class: LOCKUP, oncontextmenu: context,
            LockupArtwork { item: item.clone(), width, aspect }
            div { class: CAPTION,
                div { class: TITLE,
                    if let Some(route) = linked.filter(|_| !video) {
                        a {
                            class: "cursor-pointer hover:underline",
                            tabindex: "0",
                            onclick: move |_| nav.go(route.clone()),
                            "{item.title}"
                        }
                    } else {
                        span { "{item.title}" }
                    }
                    if item.explicit {
                        ExplicitBadge {}
                    }
                    AiBadge { id: item.id.clone(), title: item.title.clone(), names: item.subtitle.clone() }
                }
                div { class: SUBTITLE,
                    if video {
                        "{item.subtitle}"
                    } else {
                        Byline { item: item }
                    }
                }
            }
        }
    }
}

/// A song row inside a shelf: 40px art, title, byline.
#[component]
fn TrackCard(track: Track, onplay: Callback<()>) -> Element {
    let runtime = use_runtime();
    let menu = use_menu();
    let heard = use_context::<Heard>();
    let heard_here = current(heard, &track.video_id);
    let playing = heard_here == Some(true);
    let item = Item {
        kind: Kind::Song,
        subtitle: track
            .album
            .as_ref()
            .map(|a| a.name.clone())
            .unwrap_or_default(),
        artists: track.artists.clone(),
        ..Item::default()
    };
    let (asked, more) = (track.clone(), track.clone());
    let label = if playing { tr("Pause") } else { tr("Play") };
    let symbol = if playing { "PauseFill" } else { "PlayFill" };
    rsx! {
        div {
            class: "group/track grid h-[55px] grid-cols-[40px_minmax(0,1fr)_auto] items-center gap-x-3 py-[7.5px] pr-3.5 pl-0 [contain:layout_style]",
            oncontextmenu: move |event: MouseEvent| {
                event.prevent_default();
                menu.show(asked.clone(), &event);
            },
            button {
                class: "group/art relative w-10 rounded-artwork-sm",
                "aria-label": "{label} {track.title}",
                onclick: move |_| {
                    if heard_here.is_some() {
                        runtime.player().play_pause();
                    } else {
                        onplay.call(());
                    }
                },
                TrackArt { id: track.video_id.clone(), thumbnail: track.thumbnail.clone(), width: 40 }
                if heard_here.is_some() {
                    PlayingIndicator {
                        playing,
                        class: "pointer-events-none absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 group-hover/track:invisible",
                    }
                }
                span {
                    class: "absolute inset-0 grid place-items-center rounded-[inherit] bg-lockup-hover text-white opacity-0 transition-opacity duration-100 ease-in-out group-hover/track:opacity-100 group-focus-visible/art:opacity-100",
                    "aria-hidden": "true",
                    Icon { name: symbol, size: 16 }
                }
            }
            div { class: "flex min-w-0 flex-col gap-px px-1",
                div { class: "flex min-w-0 items-center type-body",
                    button { class: "min-w-0 truncate text-left", onclick: move |_| onplay.call(()), "{track.title}" }
                    if track.explicit {
                        ExplicitBadge {}
                    }
                    AiBadge { id: track.video_id.clone(), title: track.title.clone(), names: track.artist_line() }
                }
                div { class: "truncate type-callout text-secondary",
                    Byline { item }
                }
            }
            button {
                class: ROW_MORE,
                "aria-label": fill("More options for {title}", &[("title", &track.title)]),
                onclick: move |event: MouseEvent| {
                    event.stop_propagation();
                    menu.show(more.clone(), &event);
                },
                Icon { name: "Ellipsis", size: 18 }
            }
        }
    }
}

/// A shelf of songs: clicking one plays them all from there.
#[component]
pub fn TrackCards(tracks: Vec<Track>, source: Source) -> Element {
    let runtime = use_runtime();
    rsx! {
        for (place, track) in tracks.clone().into_iter().enumerate() {
            li { key: "{track.video_id}-{place}",
                TrackCard {
                    track,
                    onplay: {
                        let (runtime, tracks, source) = (runtime.clone(), tracks.clone(), source.clone());
                        move |()| runtime.play_list(tracks.clone(), place, source.clone())
                    },
                }
            }
        }
    }
}
