//! The song list of an album, playlist or library.

use ciel_core::clock;
use ciel_core::{model::Track, player::Source};
use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::{
    icons::Icon,
    nav::{Route, use_nav},
    state::{Heard, use_runtime},
    ui::{
        art::TrackArt,
        cards::PlayingIndicator,
        controls::{AiBadge, ExplicitBadge},
        menu::use_menu,
    },
};

const CELL: &str = "flex h-full min-w-0 items-center";
const COLUMNS: &str =
    "grid-cols-[minmax(0,36.5fr)_minmax(0,25.25fr)_minmax(0,25.25fr)_minmax(0,13fr)]";
const ROW: &str = "group/row relative grid items-center bg-transparent [contain:layout_style] hover:bg-tracklist-hover data-current:bg-[color-mix(in_srgb,var(--systemPrimary)_12%,transparent)] before:pointer-events-none before:absolute before:inset-x-0 before:top-0 before:border-t-[0.5px] before:border-t-divider hover:before:border-t-transparent data-current:before:border-t-transparent [&:hover+&]:before:border-t-transparent [&[data-current]+&]:before:border-t-transparent";
const ALBUM_ROW: &str = "h-[46px] grid-cols-[minmax(0,1fr)_auto] rounded-row [content-visibility:auto] [contain-intrinsic-size:auto_46px]";
const PLAYLIST_ROW: &str = "h-[54px] rounded-[12px] [content-visibility:auto] [contain-intrinsic-size:auto_54px] max-md:grid-cols-[minmax(0,1fr)_auto]";
/// Marks on a row being dragged, and on the one it is over.
const DRAGGED: &str = "data-dragging:opacity-40 data-over:before:absolute data-over:before:inset-x-2.5 data-over:before:-top-px data-over:before:border-t-2 data-over:before:border-t-key";
const LINK: &str =
    "cursor-pointer text-inherit hover:underline group-data-current/row:text-primary";

/// A click on a song's cover or number, or a double click on its row, plays the whole list
/// from there. An album numbers its rows; anything else shows each song's cover and album.
// shortcut: version 2 virtualised lists over 80 rows; here the browser just skips drawing
// off-screen ones.
/// Drag a row to another place in the list.
#[derive(Clone, Copy, PartialEq)]
struct Reorder {
    from: Signal<Option<usize>>,
    over: Signal<Option<usize>>,
    done: EventHandler<(usize, usize)>,
}

#[component]
pub fn TrackList(
    tracks: Vec<Track>,
    source: Source,
    #[props(default)] numbered: bool,
    /// What a row plays, when the rows are only part of a list.
    #[props(default)]
    queue: Option<Vec<Track>>,
    /// Given when the rows can be dragged into another order: from, to.
    #[props(default)]
    onmove: Option<EventHandler<(usize, usize)>>,
) -> Element {
    let runtime = use_runtime();
    let (from, over) = (use_signal(|| None), use_signal(|| None));
    let reorder = onmove.map(|done| Reorder { from, over, done });
    rsx! {
        div {
            class: "mx-(--body-gutter) type-callout text-secondary",
            "data-variant": if numbered { "album" } else { "playlist" },
            role: "table",
            "aria-label": tr("Songs"),
            if !numbered {
                div {
                    class: "grid h-8 items-center {COLUMNS} type-callout-emphasized text-secondary max-md:hidden",
                    "aria-hidden": "true",
                    div { class: "{CELL} gap-3 ps-[7px]", {tr("Song")} }
                    div { class: "{CELL} pe-2.5 max-md:hidden", {tr("Artist")} }
                    div { class: "{CELL} pe-4 max-md:hidden", {tr("Album")} }
                    div { class: "{CELL} relative justify-end pe-[18px] type-body tabular-nums", {tr("Time")} }
                }
            }
            for (place, track) in tracks.clone().into_iter().enumerate() {
                Row {
                    key: "{place}-{track.video_id}",
                    track,
                    place,
                    numbered,
                    reorder,
                    onplay: {
                        let (runtime, source) = (runtime.clone(), source.clone());
                        let list = queue.clone().unwrap_or_else(|| tracks.clone());
                        let id = tracks[place].video_id.clone();
                        let at = match queue.is_some() {
                            true => list.iter().position(|t| t.video_id == id).unwrap_or(0),
                            false => place,
                        };
                        move |()| runtime.play_list(list.clone(), at, source.clone())
                    },
                }
            }
        }
    }
}

#[component]
fn Row(
    track: Track,
    place: usize,
    numbered: bool,
    reorder: Option<Reorder>,
    onplay: EventHandler<()>,
) -> Element {
    let runtime = use_runtime();
    let nav = use_nav();
    let menu = use_menu();
    let heard = use_context::<Heard>();
    let (current, playing) = {
        let now = heard.now.read();
        let current = now
            .track
            .as_ref()
            .is_some_and(|t| t.video_id == track.video_id);
        (current, current && (now.playing || now.loading))
    };
    // The playing song's button pauses it; any other starts the list from here.
    let press = use_callback(move |()| match current {
        true => runtime.player().play_pause(),
        false => onplay.call(()),
    });
    let columns = if numbered { "" } else { COLUMNS };
    let height = if numbered { ALBUM_ROW } else { PLAYLIST_ROW };
    let lead = if numbered { "" } else { "ms-[7px]" };
    let tone = if numbered {
        "text-primary"
    } else {
        "bg-lockup-hover text-white"
    };
    let end = if numbered { "pe-3" } else { "pe-[18px]" };
    let press_label = format!(
        "{} {}",
        if playing { tr("Pause") } else { tr("Play") },
        track.title
    );
    let glyph = if playing { "PauseFill" } else { "PlayFill" };
    let number = track.index.unwrap_or(place as u32 + 1);
    let length = track.duration_sec.map(clock).unwrap_or_default();
    let (for_menu, for_context) = (track.clone(), track.clone());
    rsx! {
        div {
            class: "{ROW} {columns} {height} {DRAGGED}",
            "data-current": current.then_some("true"),
            "data-over": reorder.is_some_and(|r| (r.over)() == Some(place)).then_some("true"),
            "data-dragging": reorder.is_some_and(|r| (r.from)() == Some(place)).then_some("true"),
            draggable: if reorder.is_some() { "true" } else { "false" },
            ondragstart: move |_| {
                if let Some(mut r) = reorder {
                    r.from.set(Some(place));
                }
            },
            ondragover: move |event| {
                let Some(mut r) = reorder else {
                    return;
                };
                event.prevent_default();
                if *r.over.peek() != Some(place) {
                    r.over.set(Some(place));
                }
            },
            ondragend: move |_| {
                if let Some(mut r) = reorder {
                    r.from.set(None);
                    r.over.set(None);
                }
            },
            ondrop: move |event| {
                event.prevent_default();
                let Some(mut r) = reorder else {
                    return;
                };
                if let Some(start) = r.from.take()
                    && start != place
                {
                    r.done.call((start, place));
                }
                r.over.set(None);
            },
            ondoubleclick: move |_| press.call(()),
            oncontextmenu: move |event| {
                event.prevent_default();
                menu.show(for_context.clone(), &event);
            },
            div { class: "{CELL} gap-3",
                div {
                    class: "relative grid w-10 shrink-0 place-items-center {lead}",
                    if !numbered {
                        TrackArt { id: track.video_id.clone(), thumbnail: track.thumbnail.clone(), width: 40 }
                        if current {
                            PlayingIndicator { playing, class: "pointer-events-none absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 group-hover/row:invisible" }
                        }
                    } else if current {
                        PlayingIndicator { playing, class: "text-primary group-hover/row:invisible" }
                    } else {
                        span { class: "type-body text-secondary group-hover/row:invisible", "{number}" }
                    }
                    button {
                        class: "absolute inset-0 grid place-items-center rounded-artwork-sm opacity-0 group-hover/row:opacity-100 focus-visible:opacity-100 {tone}",
                        "aria-label": "{press_label}",
                        onclick: move |_| press.call(()),
                        Icon { name: glyph, size: if numbered { 16 } else { 18 } }
                    }
                }
                div {
                    class: "flex min-w-0 flex-col",
                    div { class: "flex min-w-0 items-center",
                        span { class: "truncate type-body text-primary", "{track.title}" }
                        if track.explicit {
                            ExplicitBadge {}
                        }
                        AiBadge { id: track.video_id.clone(), title: track.title.clone(), names: track.artist_line() }
                    }
                    if numbered && !track.artists.is_empty() {
                        div { class: "truncate type-callout", Artists { track: track.clone() } }
                    }
                }
            }
            if !numbered {
                div { class: "{CELL} pe-2.5 max-md:hidden",
                    span { class: "truncate type-body", Artists { track: track.clone() } }
                }
                div { class: "{CELL} pe-4 max-md:hidden",
                    span { class: "truncate type-body",
                        if let Some(album) = track.album.clone() {
                            if let Some(id) = album.id {
                                a {
                                    class: LINK,
                                    tabindex: "0",
                                    onclick: move |_| nav.go(Route::Album(id.clone())),
                                    "{album.name}"
                                }
                            } else {
                                "{album.name}"
                            }
                        }
                    }
                }
            }
            div {
                class: "{CELL} relative justify-end type-body tabular-nums {end}",
                // The "…" takes the time's place on hover.
                span {
                    class: "group-focus-within/row:invisible group-hover/row:invisible",
                    "{length}"
                }
                button {
                    class: "absolute end-2.5 hidden size-7 place-items-center rounded-full text-key group-focus-within/row:grid group-hover/row:grid hover:bg-quinary",
                    "aria-label": fill("More options for {title}", &[("title", &track.title)]),
                    "aria-haspopup": "menu",
                    onclick: move |event| menu.show(for_menu.clone(), &event),
                    Icon { name: "Ellipsis", size: 16 }
                }
            }
        }
    }
}

/// The artists, those with a page as links to it.
#[component]
fn Artists(track: ciel_core::model::Track) -> Element {
    let nav = use_nav();
    rsx! {
        for (place, artist) in track.artists.into_iter().enumerate() {
            span { key: "{place}-{artist.name}",
                if place > 0 {
                    ", "
                }
                if let Some(id) = artist.id {
                    a {
                        class: LINK,
                        tabindex: "0",
                        onclick: move |_| nav.go(Route::Artist(id.clone())),
                        "{artist.name}"
                    }
                } else {
                    "{artist.name}"
                }
            }
        }
    }
}
