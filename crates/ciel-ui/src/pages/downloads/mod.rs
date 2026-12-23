//! Downloads page: header, Songs / Artists / Albums tabs and their actions.

mod groups;
mod hero;
mod songs;
mod strip;

use std::{collections::HashSet, path::PathBuf, sync::Arc};

use ciel_core::{
    model::Track,
    player::{Source, SourceKind},
};
use ciel_runtime::{Runtime, files, files::Saved};
use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::{
    nav::Route,
    state::{Heard, SavedChanged, use_runtime},
    ui::{
        detail::FOOTER,
        dialog::ConfirmDialog,
        header::BackButton,
        toast::{Toasts, use_toasts},
    },
};

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Songs,
    Artists,
    Albums,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Sort {
    Recent,
    Title,
    Artist,
    Album,
    Largest,
}

impl Sort {
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::Recent, "Recently downloaded"),
        (Self::Title, "Title (A to Z)"),
        (Self::Artist, "Artist"),
        (Self::Album, "Album"),
        (Self::Largest, "Largest size"),
    ];
}

/// What the page is showing and doing.
#[derive(Clone, Copy, PartialEq)]
pub struct View {
    pub tab: Signal<Tab>,
    pub sort: Signal<Sort>,
    pub grid: Signal<bool>,
    /// Search text, once the box is open.
    pub search: Signal<Option<String>>,
    /// The songs ticked, while songs are being chosen.
    pub chosen: Signal<Option<HashSet<PathBuf>>>,
    /// The "remove everything?" confirmation.
    pub clearing: Signal<bool>,
    /// Counts "Scan folder" presses.
    pub scans: Signal<u32>,
}

pub fn source() -> Source {
    Source {
        title: tr("Downloads").to_owned(),
        kind: SourceKind::Other,
        id: None,
    }
}

/// Whether this song is the current one from this page, and whether it is playing.
pub fn heard_here(heard: Heard, track: &Track) -> Option<bool> {
    let (entries, at) = &*heard.queue.read();
    let from = entries.get(*at).and_then(|entry| entry.source.as_ref());
    if from != Some(&source()) {
        return None;
    }
    let now = heard.now.read();
    let same = now.track.as_ref()?.video_id == track.video_id;
    same.then_some(now.playing || now.loading)
}

pub fn size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let bytes = bytes as f64;
    match bytes {
        b if b <= 0.0 => "0 MB".to_owned(),
        b if b < KB * KB => format!("{} KB", (b / KB).round().max(1.0)),
        b if b >= KB * KB * KB => format!("{:.2} GB", b / (KB * KB * KB)),
        b => format!("{:.1} MB", b / (KB * KB)),
    }
}

fn duration(seconds: f64) -> String {
    let seconds = seconds.max(0.0).round() as u64;
    let minutes = (seconds + 30) / 60;
    match (seconds, minutes / 60, minutes % 60) {
        (0, ..) => tr("0 min").to_owned(),
        (1..60, ..) => fill("{seconds} sec", &[("seconds", &seconds)]),
        (_, 0, _) => fill("{minutes} min", &[("minutes", &minutes)]),
        (_, hours, 0) => fill("{hours} hr", &[("hours", &hours)]),
        (_, hours, rest) => fill(
            "{hours} hr {rest} min",
            &[("hours", &hours), ("rest", &rest)],
        ),
    }
}

fn count(n: usize, what: &str) -> String {
    let (one, many) = match what {
        "song" => ("1 song", "{count} songs"),
        _ => ("1 album", "{count} albums"),
    };
    match n {
        1 => tr(one).to_owned(),
        _ => fill(many, &[("count", &n)]),
    }
}

/// Songs matching the search, in the chosen order.
fn shown(all: &[Saved], words: &str, sort: Sort) -> Vec<Saved> {
    let words = words.trim().to_lowercase();
    let album = |s: &Saved| {
        let name = s.track.album.as_ref().map(|a| a.name.to_lowercase());
        name.unwrap_or_default()
    };
    let title = |s: &Saved| s.track.title.to_lowercase();
    let artist = |s: &Saved| s.track.artist_line().to_lowercase();
    let mut found: Vec<Saved> = all
        .iter()
        .filter(|s| {
            let kind = s.path.extension().and_then(|e| e.to_str()).unwrap_or("");
            words.is_empty()
                || [title(s), artist(s), album(s), kind.to_lowercase()]
                    .iter()
                    .any(|text| text.contains(&words))
        })
        .cloned()
        .collect();
    match sort {
        Sort::Recent => found.sort_by_cached_key(|s| (std::cmp::Reverse(s.changed), title(s))),
        Sort::Title => found.sort_by_cached_key(title),
        Sort::Artist => found.sort_by_cached_key(|s| (artist(s), title(s))),
        Sort::Album => found.sort_by_cached_key(|s| (album(s), s.track.index)),
        Sort::Largest => found.sort_by_cached_key(|s| (std::cmp::Reverse(s.bytes), title(s))),
    }
    found
}

/// Deletes these downloads and says how it went.
pub fn remove(
    runtime: Arc<Runtime>,
    paths: Vec<PathBuf>,
    done: String,
    toasts: Toasts,
    mut changed: Signal<u32>,
) {
    dioxus::core::spawn_forever(async move {
        let Some(downloads) = runtime.downloads().cloned() else {
            return;
        };
        let gone = tokio::task::spawn_blocking(move || files::delete(&downloads, &paths)).await;
        toasts.say(match gone {
            Ok(Ok(())) => done,
            _ => tr("Couldn’t remove the download").to_owned(),
        });
        *changed.write() += 1;
    });
}

#[component]
pub fn Downloads() -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let changed = use_context::<SavedChanged>().0;
    let view = View {
        tab: use_signal(|| Tab::Songs),
        sort: use_signal(|| Sort::Recent),
        grid: use_signal(|| false),
        search: use_signal(|| None),
        chosen: use_signal(|| None),
        clearing: use_signal(|| false),
        scans: use_signal(|| 0),
    };
    let found = use_resource({
        let downloads = runtime.downloads().cloned();
        move || {
            changed();
            (view.scans)();
            let downloads = downloads.clone();
            async move {
                let read = tokio::task::spawn_blocking(move || {
                    downloads.map(|d| files::downloaded(&d)).unwrap_or_default()
                });
                read.await.unwrap_or_default()
            }
        }
    });
    let all = found.read().clone().unwrap_or_default();
    let words = (view.search)().unwrap_or_default();
    let listed = shown(&all, &words, (view.sort)());
    let tracks: Vec<Track> = listed.iter().map(|s| s.track.clone()).collect();
    let albums = groups::albums(&listed);
    let artists = groups::artists(&listed);
    let every_album = groups::albums(&all);
    let seconds: f64 = all.iter().filter_map(|s| s.track.duration_sec).sum();
    let bytes: u64 = all.iter().map(|s| s.bytes).sum();
    let summary = [
        Some(count(all.len(), "song")),
        (!every_album.is_empty()).then(|| count(every_album.len(), "album")),
        (bytes > 0).then(|| size(bytes)),
        (seconds > 0.0).then(|| duration(seconds)),
    ];
    let summary = summary
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    let counts = [
        (Tab::Songs, tr("Songs"), listed.len()),
        (Tab::Artists, tr("Artists"), artists.len()),
        (Tab::Albums, tr("Albums"), albums.len()),
    ];
    rsx! {
        div { class: "pb-24",
            div { class: "mx-(--body-gutter) pt-5", BackButton {} }
            hero::Hero {
                view,
                summary,
                all: all.clone(),
                tracks: tracks,
            }
            strip::Strip {}
            div { class: "mx-(--body-gutter) mb-5 flex flex-wrap items-center justify-between gap-3",
                div {
                    class: "inline-flex items-center gap-0.5 rounded-pill bg-quinary p-[3px] shadow-[inset_0_0_0_0.75px_var(--systemQuaternary)]",
                    role: "tablist",
                    "aria-label": tr("Downloads views"),
                    for (tab, label, number) in counts {
                        {
                            let active = (view.tab)() == tab;
                            let tone = if active {
                                "bg-page text-primary shadow-[0_1px_4px_rgb(0_0_0/0.25)]"
                            } else {
                                "text-secondary hover:text-primary"
                            };
                            let mut chosen = view.tab;
                            rsx! {
                                button {
                                    key: "{label}",
                                    r#type: "button",
                                    class: "rounded-pill px-4 py-1.5 type-callout-emphasized transition-[background-color,color,box-shadow] duration-150 {tone}",
                                    role: "tab",
                                    "aria-selected": "{active}",
                                    onclick: move |_| chosen.set(tab),
                                    "{label}"
                                    span { class: "ml-1.5 type-caption-1 text-secondary tabular-nums", "{number}" }
                                }
                            }
                        }
                    }
                }
                songs::Choosing { view, listed: listed.clone() }
            }
            if found.read().is_none() {
                div {}
            } else if all.is_empty() {
                hero::Nothing { view }
            } else if listed.is_empty() {
                div { class: "mx-(--body-gutter) py-14 text-center type-body text-secondary",
                    {fill("No downloaded music matching “{words}”", &[("words", &words)])}
                }
            } else if (view.tab)() == Tab::Songs {
                if (view.grid)() {
                    songs::Grid { view, listed: listed }
                } else {
                    songs::Table { view, listed: listed }
                }
            } else if (view.tab)() == Tab::Albums {
                groups::Groups { groups: albums, round: false, grid: (view.grid)() }
            } else {
                groups::Groups { groups: artists, round: true, grid: (view.grid)() }
            }
            if !all.is_empty() {
                footer { class: FOOTER, p { {tr("Stored locally in Music/Ciel")} } }
            }
            if (view.clearing)() {
                ConfirmDialog {
                    title: tr("Remove all downloaded songs?"),
                    description: fill(if all.len() == 1 { "This deletes 1 saved audio file along with downloaded lyrics and animated art sidecars from Music/Ciel." } else { "This deletes {count} saved audio files along with downloaded lyrics and animated art sidecars from Music/Ciel." }, &[("count", &all.len())]),
                    confirm: tr("Remove All"),
                    oncancel: {
                        let mut clearing = view.clearing;
                        move |()| clearing.set(false)
                    },
                    onconfirm: move |()| {
                        let mut clearing = view.clearing;
                        clearing.set(false);
                        let paths = all.iter().map(|s| s.path.clone()).collect();
                        let done = tr("Removed all downloads").to_owned();
                        remove(runtime.clone(), paths, done, toasts, changed);
                    },
                }
            }
        }
    }
}

/// Where the Download settings are.
pub fn settings() -> Route {
    Route::Setting(crate::pages::settings::Which::Downloads)
}
