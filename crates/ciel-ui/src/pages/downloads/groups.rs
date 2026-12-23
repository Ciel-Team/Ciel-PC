//! Downloads by album or by artist.

use ciel_runtime::files::Saved;
use dioxus::prelude::*;

use super::{count, heard_here, remove, size, songs::GRID, source};
use crate::i18n::{fill, tr};
use crate::{
    icons::Icon,
    nav::{Route, use_nav},
    state::{Heard, SavedChanged, use_runtime},
    ui::{art::TrackArt, cards::PlayingIndicator, toast::use_toasts},
};

#[derive(Clone, PartialEq)]
pub struct Group {
    key: String,
    /// The album's or artist's page, when the file says which.
    page: Option<Route>,
    title: String,
    /// The artists of an album.
    line: String,
    songs: Vec<Saved>,
}

/// Groups songs by key: biggest groups first, then by name.
fn together(songs: &[Saved], name: impl Fn(&Saved) -> (String, Option<Route>)) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for song in songs {
        let (title, page) = name(song);
        let key = page
            .as_ref()
            .map_or_else(|| title.to_lowercase(), |page| page.key());
        match groups.iter_mut().find(|group| group.key == key) {
            Some(group) => group.songs.push(song.clone()),
            None => {
                let artists = song.track.artist_line();
                let line = match artists.is_empty() {
                    true => tr("Unknown Artist").to_owned(),
                    false => artists,
                };
                groups.push(Group {
                    key,
                    page,
                    title,
                    line,
                    songs: vec![song.clone()],
                });
            }
        }
    }
    groups.sort_by_cached_key(|g| (std::cmp::Reverse(g.songs.len()), g.title.to_lowercase()));
    groups
}

pub fn albums(songs: &[Saved]) -> Vec<Group> {
    together(songs, |song| {
        let album = song.track.album.as_ref();
        let name = album.map(|a| a.name.trim()).filter(|name| !name.is_empty());
        let page = album.and_then(|a| a.id.clone()).map(Route::Album);
        let name = name.unwrap_or(tr("Singles & Loose Tracks"));
        (name.to_owned(), page)
    })
}

pub fn artists(songs: &[Saved]) -> Vec<Group> {
    together(songs, |song| {
        let artist = song.track.artists.first();
        let name = artist
            .map(|a| a.name.trim())
            .filter(|name| !name.is_empty());
        let page = artist.and_then(|a| a.id.clone()).map(Route::Artist);
        (name.unwrap_or(tr("Unknown Artist")).to_owned(), page)
    })
}

#[component]
pub fn Groups(groups: Vec<Group>, round: bool, grid: bool) -> Element {
    let class = match grid {
        true => GRID,
        false => "mx-(--body-gutter) divide-y divide-divider",
    };
    rsx! {
        ul { class,
            for group in groups {
                One { key: "{group.key}", group, round, grid }
            }
        }
    }
}

#[component]
fn One(group: Group, round: bool, grid: bool) -> Element {
    let runtime = use_runtime();
    let nav = use_nav();
    let toasts = use_toasts();
    let heard = use_context::<Heard>();
    let changed = use_context::<SavedChanged>().0;
    let here = group.songs.iter().find_map(|s| heard_here(heard, &s.track));
    let playing = here == Some(true);
    let glyph = if playing { "PauseFill" } else { "PlayFill" };
    let title = group.title.clone();
    let said = match (round, playing) {
        (true, true) => "Pause songs by {title}",
        (true, false) => "Play songs by {title}",
        (false, true) => "Pause {title}",
        (false, false) => "Play {title}",
    };
    let label = fill(said, &[("title", &title)]);
    let tracks: Vec<_> = group.songs.iter().map(|s| s.track.clone()).collect();
    let player = runtime.clone();
    let press = use_callback(move |()| match here {
        Some(_) => player.player().play_pause(),
        None => player.play_list(tracks.clone(), 0, source()),
    });
    let songs = group.songs.clone();
    let name = title.clone();
    let delete = use_callback(move |()| {
        let paths = songs.iter().map(|s| s.path.clone()).collect();
        let done = fill("Removed {name} downloads", &[("name", &name)]);
        remove(runtime.clone(), paths, done, toasts, changed);
    });
    let bytes: u64 = group.songs.iter().map(|s| s.bytes).sum();
    let mut about = vec![count(group.songs.len(), "song")];
    if bytes > 0 && (!round || !grid) {
        about.push(size(bytes));
    }
    if !round && !grid {
        about.insert(0, group.line.clone());
    }
    let about = about.join(" · ");
    let first = group
        .songs
        .first()
        .map(|s| s.track.clone())
        .unwrap_or_default();
    let shape = if round {
        "9999px"
    } else {
        "var(--radius-artwork-small)"
    };
    let page = group.page.clone();
    let name = match page {
        Some(page) => rsx! {
            a { class: "cursor-pointer hover:underline", tabindex: "0", onclick: move |_| nav.go(page.clone()), "{title}" }
        },
        None => rsx! { "{title}" },
    };
    if !grid {
        let art = if round {
            "size-12 rounded-full"
        } else {
            "size-13 rounded-artwork-sm"
        };
        return rsx! {
            li { class: "group/row flex items-center gap-3.5 rounded-row px-2 py-2.5 transition-colors hover:bg-tracklist-hover",
                div { class: "relative shrink-0 overflow-hidden artwork-stroke {art}",
                    TrackArt { id: first.video_id.clone(), thumbnail: first.thumbnail, width: 56, radius: shape }
                    if here.is_some() {
                        PlayingIndicator { playing, class: "pointer-events-none absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 group-hover/row:invisible" }
                    }
                }
                div { class: "min-w-0 flex-1",
                    div { class: "truncate type-body-emphasized text-primary", {name} }
                    div { class: "truncate type-callout text-secondary", "{about}" }
                }
                button {
                    r#type: "button",
                    class: "grid size-8 place-items-center rounded-full bg-quaternary text-primary hover:brightness-125",
                    "aria-label": "{label}",
                    title: if playing { tr("Pause") } else { tr("Play downloaded songs") },
                    onclick: move |_| press.call(()),
                    Icon { name: glyph, size: 13 }
                }
                if !round {
                    button {
                        r#type: "button",
                        class: "grid size-8 place-items-center rounded-full bg-quinary text-secondary hover:bg-red/20 hover:text-red",
                        "aria-label": fill("Remove {title} downloads", &[("title", &group.title)]),
                        title: tr("Remove downloaded songs"),
                        onclick: move |_| delete.call(()),
                        Icon { name: "Trash", size: 14 }
                    }
                }
            }
        };
    }
    if round {
        return rsx! {
            li { class: "group flex flex-col items-center text-center",
                div { class: "group/art relative mb-2 w-full overflow-hidden rounded-full bg-quinary artwork-stroke shadow-[0_6px_16px_rgb(0_0_0/0.16)]",
                    TrackArt { id: first.video_id.clone(), thumbnail: first.thumbnail, width: 260, radius: "9999px" }
                    if here.is_some() {
                        PlayingIndicator { playing, class: "pointer-events-none absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 z-1 group-hover/art:invisible" }
                    }
                    div { class: "pointer-events-none absolute inset-0 z-2 grid place-items-center rounded-full bg-lockup-hover opacity-0 transition-opacity duration-100 ease-in-out group-focus-visible/art:opacity-100 group-hover/art:opacity-100 [@media(hover:none)]:opacity-100",
                        button {
                            r#type: "button",
                            class: "pointer-events-auto grid size-10 place-items-center rounded-full bg-thin-material text-white group-hover/art:[backdrop-filter:saturate(180%)_blur(16px)] hover:bg-key-bg",
                            "aria-label": "{label}",
                            onclick: move |_| press.call(()),
                            Icon { name: glyph, size: 16 }
                        }
                    }
                }
                div { class: "w-full truncate type-body text-primary", {name} }
                div { class: "type-caption-1 text-secondary", "{about}" }
            }
        };
    }
    rsx! {
        li { class: "group flex flex-col",
            div { class: "group/art relative mb-2 overflow-hidden rounded-artwork-md bg-quinary artwork-stroke",
                TrackArt { id: first.video_id.clone(), thumbnail: first.thumbnail, width: 280, radius: "var(--radius-artwork-medium)" }
                if here.is_some() {
                    PlayingIndicator { playing, class: "pointer-events-none absolute bottom-2.5 left-2.5 z-1 group-hover/art:invisible" }
                }
                div { class: "pointer-events-none absolute inset-0 z-2 rounded-[inherit] bg-lockup-hover opacity-0 transition-opacity duration-100 ease-in-out group-focus-visible/art:opacity-100 group-hover/art:opacity-100 [@media(hover:none)]:opacity-100",
                    button {
                        r#type: "button",
                        class: "pointer-events-auto absolute bottom-2.5 left-2.5 grid size-[30px] place-items-center rounded-full bg-thin-material text-white group-hover/art:[backdrop-filter:saturate(180%)_blur(16px)] hover:bg-key-bg",
                        "aria-label": "{label}",
                        onclick: move |_| press.call(()),
                        Icon { name: glyph, size: 15 }
                    }
                }
                button {
                    r#type: "button",
                    class: "absolute top-2 right-2 z-3 grid size-7 place-items-center rounded-full bg-thin-material text-white opacity-0 transition-opacity duration-100 ease-in-out group-hover/art:opacity-100 [@media(hover:none)]:opacity-100 group-hover/art:[backdrop-filter:saturate(180%)_blur(16px)] hover:bg-red/85",
                    "aria-label": fill("Remove {title} downloads", &[("title", &group.title)]),
                    title: tr("Remove downloaded songs"),
                    onclick: move |_| delete.call(()),
                    Icon { name: "Trash", size: 13 }
                }
            }
            div { class: "truncate type-callout-emphasized text-primary", {name} }
            div { class: "truncate type-caption-1 text-secondary", "{about}" }
        }
    }
}
