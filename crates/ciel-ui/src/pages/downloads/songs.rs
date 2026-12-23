//! Downloaded songs as a table or a grid, and actions for ticked songs.

use ciel_core::clock;
use ciel_core::model::Track;
use ciel_runtime::files::Saved;
use dioxus::prelude::*;

use super::{View, heard_here, remove, size, source};
use crate::i18n::{fill, tr};
use crate::{
    icons::Icon,
    nav::{Route, use_nav},
    state::{Heard, SavedChanged, use_runtime},
    ui::{
        art::TrackArt,
        cards::PlayingIndicator,
        controls::{AiBadge, ExplicitBadge},
        lossless::LosslessWave,
        menu::use_menu,
        toast::use_toasts,
    },
};

/// Same grid as the "See All" pages.
pub const GRID: &str = "mx-(--body-gutter) mt-0! mb-10 grid grid-cols-[repeat(auto-fill,minmax(170px,1fr))] gap-x-5 gap-y-6 data-wide:grid-cols-[repeat(auto-fill,minmax(240px,1fr))] max-sm:grid-cols-2 max-sm:gap-x-3 max-sm:data-wide:grid-cols-1 min-[1260px]:grid-cols-5 min-[1260px]:data-wide:grid-cols-4 min-[1580px]:grid-cols-6";
const COLUMNS: &str = "grid-cols-[minmax(0,1fr)_auto] md:grid-cols-[minmax(0,36fr)_minmax(0,22fr)_minmax(0,24fr)_minmax(0,18fr)]";
const SONG: &str = "flex h-full min-w-0 items-center gap-3";
const META: &str = "hidden h-full min-w-0 items-center pe-3 md:flex";
const TIME: &str =
    "relative flex h-full min-w-0 items-center justify-end gap-2.5 pe-2 tabular-nums";
const MORE: &str = "absolute top-2 right-2 z-3 grid size-7 place-items-center rounded-full bg-thin-material text-white opacity-0 transition-opacity duration-100 ease-in-out group-hover/art:opacity-100 [@media(hover:none)]:opacity-100 group-hover/art:[backdrop-filter:saturate(180%)_blur(16px)] focus-visible:opacity-100 focus-visible:[backdrop-filter:saturate(180%)_blur(16px)] hover:bg-key-bg";

/// A wave for a lossless file, headphones for the rest.
#[component]
fn Quality(song: Saved) -> Element {
    let kind = song.path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let lossless = ["flac", "alac", "wav"].contains(&kind.to_lowercase().as_str());
    let kind = kind.to_uppercase();
    let label = match lossless {
        true => fill("Lossless ({kind})", &[("kind", &kind)]),
        false => fill("High quality ({kind})", &[("kind", &kind)]),
    };
    rsx! {
        span {
            class: "inline-flex shrink-0 items-center ms-1.5 text-primary/75",
            title: "{label}",
            "aria-label": "{label}",
            if lossless {
                LosslessWave {}
            } else {
                Icon { name: "Headphones", size: 12 }
            }
        }
    }
}

/// Artist names, linked where they have a page.
#[component]
fn Artists(track: Track) -> Element {
    let nav = use_nav();
    if track.artists.is_empty() {
        return rsx! { {tr("Unknown Artist")} };
    }
    rsx! {
        for (place, artist) in track.artists.into_iter().enumerate() {
            span { key: "{place}-{artist.name}",
                if place > 0 {
                    ", "
                }
                if let Some(id) = artist.id {
                    a { class: "cursor-pointer hover:underline", tabindex: "0", onclick: move |_| nav.go(Route::Artist(id.clone())), "{artist.name}" }
                } else {
                    "{artist.name}"
                }
            }
        }
    }
}

/// Clicking a song pauses or resumes it if it is playing from here, otherwise plays it.
fn use_press(listed: &[Saved]) -> Callback<usize> {
    let runtime = use_runtime();
    let heard = use_context::<Heard>();
    let tracks: Vec<Track> = listed.iter().map(|s| s.track.clone()).collect();
    let mut kept = use_signal(Vec::new);
    if *kept.peek() != tracks {
        kept.set(tracks);
    }
    use_callback(move |place: usize| {
        let tracks = kept.peek().clone();
        match tracks.get(place).and_then(|t| heard_here(heard, t)) {
            Some(_) => runtime.player().play_pause(),
            None => runtime.play_list(tracks, place, source()),
        }
    })
}

fn tick(mut view: View, song: &Saved) {
    if let Some(chosen) = view.chosen.write().as_mut()
        && !chosen.remove(&song.path)
    {
        chosen.insert(song.path.clone());
    }
}

#[component]
pub fn Table(view: View, listed: Vec<Saved>) -> Element {
    let press = use_press(&listed);
    let choosing = view.chosen.read().is_some();
    rsx! {
        div { class: "mx-(--body-gutter) type-callout text-secondary", role: "table", "aria-label": tr("Downloaded songs"),
            div { class: "hidden h-8 items-center px-2 type-callout-emphasized text-secondary md:grid {COLUMNS}", "aria-hidden": "true",
                div { class: SONG,
                    if choosing {
                        span { class: "w-5 shrink-0" }
                    }
                    span { class: "w-10 shrink-0" }
                    span { {tr("Song")} }
                }
                div { class: META, span { {tr("Artist")} } }
                div { class: META, span { {tr("Album")} } }
                div { class: TIME, span { class: "w-10 text-right", {tr("Time")} } }
            }
            for (place, song) in listed.iter().cloned().enumerate() {
                Row { key: "{song.path.display()}", view, song, place, press }
            }
        }
    }
}

#[component]
fn Row(view: View, song: Saved, place: usize, press: Callback<usize>) -> Element {
    let menu = use_menu();
    let heard = use_context::<Heard>();
    let here = heard_here(heard, &song.track);
    let playing = here == Some(true);
    let checked = view.chosen.read().as_ref().map(|c| c.contains(&song.path));
    let track = song.track.clone();
    let length = track.duration_sec.map(clock).unwrap_or_default();
    let album = track.album.as_ref().map(|a| a.name.clone());
    let verb = if playing { tr("Pause") } else { tr("Play") };
    let glyph = if playing { "PauseFill" } else { "PlayFill" };
    let (for_row, for_tick, for_box) = (song.clone(), song.clone(), song.clone());
    let (for_menu, for_context) = (track.clone(), track.clone());
    let tone = match checked {
        Some(true) => "border-primary bg-primary text-page",
        _ => "border-tertiary text-transparent",
    };
    rsx! {
        div {
            class: "group/row relative grid h-[56px] items-center rounded-row px-2 transition-colors hover:bg-tracklist-hover data-current:bg-[color-mix(in_srgb,var(--systemPrimary)_12%,transparent)] {COLUMNS} before:pointer-events-none before:absolute before:inset-x-0 before:top-0 before:border-t-[0.5px] before:border-t-divider first:before:border-t-transparent",
            role: "row",
            "data-current": here.is_some().then_some("true"),
            onclick: move |_| tick(view, &for_row),
            ondoubleclick: move |_| {
                if checked.is_none() {
                    press.call(place);
                }
            },
            oncontextmenu: move |event| {
                event.prevent_default();
                menu.show(for_context.clone(), &event);
            },
            div { class: "{SONG} pe-3",
                if let Some(checked) = checked {
                    button {
                        r#type: "button",
                        class: "grid size-5 shrink-0 place-items-center rounded-full border transition-colors {tone}",
                        "aria-label": "Select {for_tick.track.title}",
                        "aria-pressed": "{checked}",
                        onclick: move |event| {
                            event.stop_propagation();
                            tick(view, &for_box);
                        },
                        Icon { name: "Checkmark", size: 12 }
                    }
                }
                div { class: "relative grid size-10 shrink-0 place-items-center overflow-hidden rounded-artwork-sm artwork-stroke",
                    TrackArt { id: track.video_id.clone(), thumbnail: track.thumbnail.clone(), width: 40 }
                    if here.is_some() {
                        PlayingIndicator { playing, class: "pointer-events-none absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 group-hover/row:invisible" }
                    }
                    if checked.is_none() {
                        button {
                            r#type: "button",
                            class: "absolute inset-0 grid place-items-center rounded-artwork-sm bg-lockup-hover text-white opacity-0 transition-opacity duration-100 group-hover/row:opacity-100 [@media(hover:none)]:opacity-100 focus-visible:opacity-100",
                            "aria-label": "{verb} {track.title}",
                            onclick: move |event| {
                                event.stop_propagation();
                                press.call(place);
                            },
                            Icon { name: glyph, size: 16 }
                        }
                    }
                }
                div { class: "min-w-0 flex-1",
                    div { class: "flex min-w-0 items-center",
                        span { class: "truncate type-body text-primary", "{track.title}" }
                        if track.explicit {
                            ExplicitBadge {}
                        }
                        AiBadge { id: track.video_id.clone(), title: track.title.clone(), names: track.artist_line() }
                        Quality { song: song.clone() }
                    }
                    div { class: "flex min-w-0 items-center gap-1.5 truncate type-callout text-secondary md:hidden",
                        span { class: "truncate", Artists { track: track.clone() } }
                        if let Some(album) = album.clone() {
                            span { "aria-hidden": "true", "·" }
                            span { class: "truncate", "{album}" }
                        }
                    }
                }
            }
            div { class: META,
                span { class: "truncate type-body text-secondary", Artists { track: track.clone() } }
            }
            div { class: META,
                if let Some(album) = album {
                    span { class: "truncate type-body text-secondary", "{album}" }
                } else {
                    span { class: "type-body text-tertiary", "—" }
                }
            }
            div { class: TIME,
                if song.bytes > 0 {
                    span { class: "w-[58px] text-right type-caption-1 text-secondary max-sm:hidden", "{size(song.bytes)}" }
                }
                span { class: "w-10 text-right type-body text-secondary group-hover/row:invisible", "{length}" }
                if checked.is_none() {
                    button {
                        r#type: "button",
                        class: "absolute end-1 hidden size-7 place-items-center rounded-full text-primary group-focus-within/row:grid group-hover/row:grid [@media(hover:none)]:grid hover:bg-quinary",
                        "aria-label": fill("More options for {title}", &[("title", &track.title)]),
                        "aria-haspopup": "menu",
                        onclick: move |event| menu.show(for_menu.clone(), &event),
                        Icon { name: "Ellipsis", size: 16 }
                    }
                }
            }
        }
    }
}

#[component]
pub fn Grid(view: View, listed: Vec<Saved>) -> Element {
    let press = use_press(&listed);
    rsx! {
        ul { class: GRID, "aria-label": tr("Downloaded songs grid"),
            for (place, song) in listed.iter().cloned().enumerate() {
                Cover { key: "{song.path.display()}", view, song, place, press }
            }
        }
    }
}

#[component]
fn Cover(view: View, song: Saved, place: usize, press: Callback<usize>) -> Element {
    let menu = use_menu();
    let heard = use_context::<Heard>();
    let here = heard_here(heard, &song.track);
    let playing = here == Some(true);
    let checked = view.chosen.read().as_ref().map(|c| c.contains(&song.path));
    let track = song.track.clone();
    let verb = if playing { tr("Pause") } else { tr("Play") };
    let glyph = if playing { "PauseFill" } else { "PlayFill" };
    let for_tick = song.clone();
    let for_menu = track.clone();
    let tone = match checked {
        Some(true) => "border-white bg-white text-black",
        _ => "border-white/70 bg-black/45 text-transparent",
    };
    rsx! {
        li { class: "group flex min-w-0 flex-col",
            div { class: "group/art relative mb-2 overflow-hidden rounded-artwork-md bg-quinary artwork-stroke",
                TrackArt { id: track.video_id.clone(), thumbnail: track.thumbnail.clone(), width: 280, radius: "var(--radius-artwork-medium)" }
                if here.is_some() {
                    PlayingIndicator { playing, class: "pointer-events-none absolute bottom-2.5 left-2.5 z-1 group-hover/art:invisible" }
                }
                if let Some(checked) = checked {
                    button {
                        r#type: "button",
                        class: "absolute inset-0 z-2",
                        "aria-label": fill("Select {title}", &[("title", &track.title)]),
                        "aria-pressed": "{checked}",
                        onclick: move |_| tick(view, &for_tick),
                        span { class: "absolute top-2 right-2 grid size-6 place-items-center rounded-full border {tone}",
                            Icon { name: "Checkmark", size: 13 }
                        }
                    }
                } else {
                    button {
                        r#type: "button",
                        class: "absolute inset-0 z-1 rounded-[inherit]",
                        "aria-label": "{verb} {track.title}",
                        onclick: move |_| press.call(place),
                    }
                    div { class: "pointer-events-none absolute inset-0 z-2 rounded-[inherit] bg-lockup-hover opacity-0 transition-opacity duration-100 ease-in-out group-focus-visible/art:opacity-100 group-hover/art:opacity-100 [@media(hover:none)]:opacity-100",
                        button {
                            r#type: "button",
                            class: "pointer-events-auto absolute bottom-2.5 left-2.5 grid size-[30px] place-items-center rounded-full bg-thin-material text-white group-hover/art:[backdrop-filter:saturate(180%)_blur(16px)] group-focus-visible/art:[backdrop-filter:saturate(180%)_blur(16px)] hover:bg-key-bg",
                            "aria-label": "{verb} {track.title}",
                            onclick: move |event| {
                                event.stop_propagation();
                                press.call(place);
                            },
                            Icon { name: glyph, size: 16 }
                        }
                    }
                    button {
                        r#type: "button",
                        class: MORE,
                        "aria-label": fill("More options for {title}", &[("title", &track.title)]),
                        "aria-haspopup": "menu",
                        onclick: move |event| menu.show(for_menu.clone(), &event),
                        Icon { name: "Ellipsis", size: 16 }
                    }
                }
            }
            div { class: "flex min-w-0 items-center",
                span { class: "truncate type-body-emphasized text-primary", "{track.title}" }
                if track.explicit {
                    ExplicitBadge {}
                }
                AiBadge { id: track.video_id.clone(), title: track.title.clone(), names: track.artist_line() }
                Quality { song: song.clone() }
            }
            div { class: "truncate type-caption-1 text-secondary",
                Artists { track: track }
                if song.bytes > 0 {
                    " · {size(song.bytes)}"
                }
            }
        }
    }
}

/// How many are ticked, and what to do with them.
#[component]
pub fn Choosing(view: View, listed: Vec<Saved>) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let changed = use_context::<SavedChanged>().0;
    let mut chosen = view.chosen;
    let Some(ticked) = chosen() else {
        return rsx! {};
    };
    let every: Vec<_> = listed.iter().map(|s| s.path.clone()).collect();
    let picked: Vec<Saved> = listed
        .into_iter()
        .filter(|s| ticked.contains(&s.path))
        .collect();
    let next = (runtime.clone(), picked.clone());
    rsx! {
        div { class: "flex flex-wrap items-center gap-2 rounded-pill bg-quinary px-3 py-1 ring-1 ring-white/10",
            span { class: "type-callout-emphasized text-primary tabular-nums", {fill("{len} selected", &[("len", &ticked.len())])} }
            button {
                r#type: "button",
                class: "rounded-pill px-2.5 py-0.5 type-caption-1 font-medium text-secondary hover:text-primary",
                onclick: move |_| chosen.set(Some(every.iter().cloned().collect())),
                {tr("Select all")}
            }
            if !ticked.is_empty() {
                button {
                    r#type: "button",
                    class: "rounded-pill bg-quaternary px-2.5 py-0.5 type-caption-1 font-medium text-primary hover:brightness-125",
                    onclick: move |_| {
                        let tracks: Vec<Track> = next.1.iter().map(|s| s.track.clone()).collect();
                        toasts.say(fill("Playing {count} next", &[("count", &tracks.len())]));
                        next.0.add(tracks, true);
                        chosen.set(None);
                    },
                    {tr("Play next")}
                }
                button {
                    r#type: "button",
                    class: "inline-flex items-center gap-1 rounded-pill bg-red/20 px-2.5 py-0.5 type-caption-1 font-semibold text-red hover:bg-red/30",
                    onclick: move |_| {
                        let paths: Vec<_> = picked.iter().map(|s| s.path.clone()).collect();
                        let done = match paths.len() {
                            1 => tr("Removed 1 downloaded song").to_owned(),
                            count => fill("Removed {count} downloaded songs", &[("count", &count)]),
                        };
                        chosen.set(None);
                        remove(runtime.clone(), paths, done, toasts, changed);
                    },
                    Icon { name: "Trash", size: 12 }
                    span { {tr("Remove")} }
                }
            }
            button {
                r#type: "button",
                class: "rounded-pill px-2 py-0.5 type-caption-1 font-semibold text-primary hover:bg-quaternary",
                onclick: move |_| chosen.set(None),
                {tr("Done")}
            }
        }
    }
}
