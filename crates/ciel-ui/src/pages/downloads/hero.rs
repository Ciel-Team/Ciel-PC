//! Downloads header (cover collage, name, buttons) and the empty-page message.

use ciel_core::model::Track;
use ciel_platform::open;
use ciel_runtime::files::Saved;
use dioxus::prelude::*;

use super::{Sort, View, settings, source};
use crate::i18n::tr;
use crate::{
    icons::Icon,
    nav::use_nav,
    state::use_runtime,
    ui::{
        art::TrackArt,
        detail::CIRCLE,
        popover::{MenuHeader, MenuItem, MenuSeparator, Popover},
    },
};

const PILL: &str = "inline-flex h-9 min-w-[150px] items-center justify-center gap-1.5 rounded-pill bg-pill-bg px-3 type-title-3-emphasized text-pill disabled:opacity-40 enabled:hover:opacity-90";

/// Four covers, or one, or a frosted tile.
#[component]
fn Collage(songs: Vec<(String, Option<String>)>) -> Element {
    let size = "w-[270px] [grid-area:artwork] max-lg:w-[220px] max-md:w-[min(270px,70vw)]";
    rsx! {
        div { class: "relative self-start rounded-artwork-lg shadow-[0_12px_28px_0_var(--radiosityShadowColor)] {size}",
            if let Some((id, thumbnail)) = songs.first().cloned() {
                div { class: "pointer-events-none absolute inset-0 -z-1 scale-88 opacity-35 blur-[22px] saturate-200", "aria-hidden": "true",
                    TrackArt { id, thumbnail, width: 80, radius: "var(--radius-artwork-large)" }
                }
            }
            if songs.len() >= 4 {
                div { class: "grid aspect-square w-full grid-cols-2 grid-rows-2 overflow-hidden rounded-artwork-lg bg-quinary artwork-stroke",
                    for (place, (id, thumbnail)) in songs.iter().take(4).cloned().enumerate() {
                        TrackArt { key: "{place}-{id}", id, thumbnail, width: 300, radius: "0px" }
                    }
                }
            } else if let Some((id, thumbnail)) = songs.first().cloned() {
                div { class: "overflow-hidden rounded-artwork-lg artwork-stroke",
                    TrackArt { id, thumbnail, width: 600, radius: "var(--radius-artwork-large)" }
                }
            } else {
                div { class: "grid aspect-square w-full place-items-center overflow-hidden rounded-artwork-lg bg-[linear-gradient(145deg,color-mix(in_srgb,var(--keyColor)_24%,var(--systemQuinary)),var(--systemQuinary))] artwork-stroke", "aria-hidden": "true",
                    div { class: "grid size-22 place-items-center rounded-full border border-white/15 bg-white/10 text-primary shadow-lg backdrop-blur-md",
                        Icon { name: "ArrowDownCircle", size: 38 }
                    }
                }
            }
        }
    }
}

#[component]
pub fn Hero(view: View, summary: String, all: Vec<Saved>, tracks: Vec<Track>) -> Element {
    let runtime = use_runtime();
    // One of each different cover.
    let mut covers: Vec<(String, Option<String>)> = Vec::new();
    for song in &all {
        let key = song.track.album.as_ref().map(|a| &a.name);
        let fresh = !covers.iter().any(|(id, _)| {
            let other = all.iter().find(|s| s.track.video_id == *id);
            other.and_then(|s| s.track.album.as_ref().map(|a| &a.name)) == key && key.is_some()
        });
        if song.track.thumbnail.is_some() && fresh && covers.len() < 4 {
            covers.push((song.track.video_id.clone(), song.track.thumbnail.clone()));
        }
    }
    let (play, shuffle) = ((runtime.clone(), tracks.clone()), (runtime, tracks.clone()));
    let mut grid = view.grid;
    let (to, to_label, glyph) = match grid() {
        true => (tr("List view"), tr("Switch to list"), "ListBullet"),
        false => (tr("Grid view"), tr("Switch to grid"), "SquareGrid2x2Fill"),
    };
    rsx! {
        div { class: "mx-(--body-gutter) mb-9 grid grid-cols-[auto_minmax(0,1fr)] grid-rows-[1fr_auto] gap-x-[34px] pt-10 [grid-template-areas:'artwork_headings'_'artwork_actions'] max-md:grid-cols-[1fr] max-md:grid-rows-[auto] max-md:justify-items-center max-md:pt-6 max-md:text-center max-md:[grid-template-areas:'artwork'_'headings'_'actions']",
            Collage { songs: covers }
            div { class: "flex flex-col pt-[37px] [grid-area:headings] max-md:items-center max-md:pt-5",
                h1 { class: "type-large-title-emphasized leading-[30px]", {tr("Downloads")} }
                p { class: "mt-1 type-large-title leading-[30px] text-key", {tr("Offline Library")} }
                p { class: "mt-1.5 type-callout-emphasized text-secondary", "{summary}" }
            }
            div { class: "mt-5 flex flex-wrap items-center justify-between gap-3 self-end [grid-area:actions] max-md:w-full max-md:justify-center",
                div { class: "flex items-center gap-3.5",
                    button {
                        r#type: "button",
                        class: CIRCLE,
                        disabled: tracks.is_empty(),
                        "aria-label": tr("Shuffle downloads"),
                        title: tr("Shuffle"),
                        onclick: move |_| shuffle.0.shuffle_list(shuffle.1.clone(), source()),
                        Icon { name: "Shuffle", size: 18 }
                    }
                    button {
                        r#type: "button",
                        class: PILL,
                        disabled: tracks.is_empty(),
                        onclick: move |_| play.0.play_list(play.1.clone(), 0, source()),
                        Icon { name: "PlayFill", size: 18 }
                        span { {tr("Play")} }
                    }
                }
                div { class: "flex items-center gap-2.5",
                    button {
                        r#type: "button",
                        class: CIRCLE,
                        "aria-label": to,
                        title: to_label,
                        onclick: move |_| grid.toggle(),
                        Icon { name: glyph, size: 16 }
                    }
                    SortAndSearch { view }
                    More { view, songs: all.len() }
                }
            }
        }
    }
}

/// Sort and Search buttons; Search expands into a box covering both.
#[component]
fn SortAndSearch(view: View) -> Element {
    let mut sorting = use_signal(|| false);
    let mut search = view.search;
    let mut sort = view.sort;
    let open = search().is_some();
    let (wide, faded, tab) = match open {
        true => (
            "w-[min(220px,calc(100vw-110px))] bg-quinary shadow-[inset_0_0_0_0.75px_var(--systemQuaternary)] [backdrop-filter:blur(16px)] sm:w-[240px]",
            "pointer-events-none opacity-0",
            "-1",
        ),
        false => ("w-[82px] bg-transparent", "opacity-100", "0"),
    };
    rsx! {
        div { class: "relative",
            div { class: "relative flex h-9 items-center justify-end overflow-hidden rounded-pill [transition:width_280ms_cubic-bezier(.42,0,.58,1),background-color_200ms_ease-in-out] {wide}",
                button {
                    r#type: "button",
                    tabindex: tab,
                    class: "{CIRCLE} shrink-0 {faded}",
                    "aria-label": tr("Sort downloads"),
                    "aria-haspopup": "menu",
                    "aria-expanded": "{sorting}",
                    title: tr("Sort"),
                    onclick: move |_| sorting.toggle(),
                    Icon { name: "Line3HorizontalDecrease", size: 17 }
                }
                button {
                    r#type: "button",
                    tabindex: tab,
                    class: "{CIRCLE} ml-2.5 shrink-0 {faded}",
                    "aria-label": tr("Search downloads"),
                    title: tr("Search"),
                    onclick: move |_| search.set(Some(String::new())),
                    Icon { name: "Magnifyingglass", size: 17 }
                }
                if let Some(words) = search() {
                    div { class: "animate-fade absolute inset-0 flex items-center gap-1.5 rounded-pill pr-1.5 pl-3",
                        Icon { name: "Magnifyingglass", size: 15, class: "shrink-0 text-secondary" }
                        input {
                            class: "m-0 min-w-0 flex-1 appearance-none border-0 bg-transparent p-0 type-body text-primary outline-none placeholder:text-tertiary",
                            r#type: "text",
                            value: "{words}",
                            placeholder: tr("Find in downloads"),
                            "aria-label": tr("Filter downloaded songs"),
                            onmounted: move |event| async move {
                                let _ = event.set_focus(true).await;
                            },
                            oninput: move |event| search.set(Some(event.value())),
                            onkeydown: move |event| {
                                if event.key() == Key::Named(NamedKey::Escape) {
                                    search.set(None);
                                }
                            },
                            onfocusout: move |_| {
                                let empty = search.peek().as_ref().is_some_and(|w| w.trim().is_empty());
                                if empty {
                                    search.set(None);
                                }
                            },
                        }
                        button {
                            r#type: "button",
                            class: "grid size-6 shrink-0 place-items-center rounded-full text-secondary hover:bg-quaternary hover:text-primary",
                            "aria-label": tr("Close download search"),
                            onclick: move |_| search.set(None),
                            Icon { name: "Xmark", size: 14 }
                        }
                    }
                }
            }
            if sorting() {
                Popover { place: "below-end", label: tr("Sort downloads"), width: "w-[228px]", onclose: move |()| sorting.set(false),
                    MenuHeader { {tr("Sort")} }
                    for (order, label) in Sort::ALL.map(|(order, label)| (order, tr(label))) {
                        MenuItem {
                            key: "{label}",
                            checked: sort() == order,
                            onselect: move |()| {
                                sort.set(order);
                                sorting.set(false);
                            },
                            "{label}"
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn More(view: View, songs: usize) -> Element {
    let runtime = use_runtime();
    let nav = use_nav();
    let mut open = use_signal(|| false);
    let (mut chosen, mut scans, mut clearing) = (view.chosen, view.scans, view.clearing);
    let choosing = chosen.read().is_some();
    rsx! {
        div {
            button {
                r#type: "button",
                class: CIRCLE,
                "aria-label": tr("More download actions"),
                "aria-haspopup": "menu",
                "aria-expanded": "{open}",
                title: tr("More"),
                onclick: move |_| open.toggle(),
                Icon { name: "Ellipsis", size: 18 }
            }
            if open() {
                Popover { place: "below-end", label: tr("Download actions"), width: "w-[240px]", onclose: move |()| open.set(false),
                    MenuItem {
                        symbol: "CheckmarkSquare",
                        disabled: songs == 0,
                        onselect: move |()| {
                            open.set(false);
                            chosen.set((!choosing).then(Default::default));
                        },
                        if choosing { {tr("Exit selection")} } else { {tr("Select songs")} }
                    }
                    MenuItem {
                        symbol: "ArrowClockwise",
                        onselect: move |()| {
                            open.set(false);
                            scans += 1;
                        },
                        {tr("Scan folder")}
                    }
                    MenuItem {
                        symbol: "Folder",
                        onselect: move |()| {
                            open.set(false);
                            if let Some(folder) = runtime.downloads().map(|d| d.songs.clone()) {
                                // Nothing is saved there until the first download.
                                let shown = std::fs::create_dir_all(&folder)
                                    .and_then(|()| open::reveal(&folder));
                                if let Err(problem) = shown {
                                    eprintln!("downloads: {problem}");
                                }
                            }
                        },
                        {tr("Open Songs Folder")}
                    }
                    MenuItem {
                        symbol: "Gear",
                        onselect: move |()| {
                            open.set(false);
                            nav.go(settings());
                        },
                        {tr("Download Settings")}
                    }
                    if songs > 0 {
                        MenuSeparator {}
                        MenuItem {
                            symbol: "Trash",
                            destructive: true,
                            onselect: move |()| {
                                open.set(false);
                                clearing.set(true);
                            },
                            {tr("Remove All Downloads")}
                        }
                    }
                }
            }
        }
    }
}

/// Nothing saved yet.
#[component]
pub fn Nothing(view: View) -> Element {
    let nav = use_nav();
    let mut scans = view.scans;
    rsx! {
        div { class: "mx-(--body-gutter) flex flex-col items-center justify-center rounded-artwork-lg bg-[linear-gradient(180deg,color-mix(in_srgb,var(--keyColor)_7%,var(--systemQuinary)),var(--systemQuinary))] px-6 py-16 text-center artwork-stroke",
            div { class: "mb-4 grid size-16 place-items-center rounded-full border border-white/15 bg-quaternary/80 text-primary shadow-md backdrop-blur-md",
                Icon { name: "ArrowDownCircle", size: 28 }
            }
            h2 { class: "type-title-2 text-primary", {tr("No Downloaded Songs")} }
            p { class: "mt-1.5 max-w-[420px] type-body text-secondary",
                {tr("Use ⋯ or Download all. Files are saved in Music/Ciel/songs.")}
            }
            div { class: "mt-6 flex flex-wrap items-center justify-center gap-3",
                button {
                    r#type: "button",
                    class: "rounded-pill bg-pill-bg px-5 py-1.5 type-callout-emphasized text-pill hover:opacity-90",
                    onclick: move |_| nav.go(settings()),
                    {tr("Downloads Settings")}
                }
                button {
                    r#type: "button",
                    class: "inline-flex items-center gap-1.5 rounded-pill border-[0.75px] border-quaternary bg-quinary px-4 py-1.5 type-callout text-primary hover:bg-quaternary",
                    onclick: move |_| scans += 1,
                    Icon { name: "ArrowClockwise", size: 14 }
                    span { {tr("Scan Folder")} }
                }
            }
        }
    }
}
