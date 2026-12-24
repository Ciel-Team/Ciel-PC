//! What the tray's card shows: the song, its controls and a short menu.

use std::sync::Arc;

use ciel_core::{
    model::Track,
    pictures::sized,
    player::{Move, Repeat},
};
use ciel_runtime::{Runtime, player::local};
use dioxus::prelude::*;

use super::{come_forward, glyph::*, lists::Lists, popup::Main, quit};
use crate::i18n::tr;
use crate::{
    nav::{Nav, use_nav},
    panel::Panels,
    player::{toggle_like, use_art, use_liked},
    state::{Heard, SavedChanged, SearchText, use_runtime},
    ui::{
        menu::{open_album, open_artist},
        toast::use_toasts,
    },
};

type Page = fn(Arc<Runtime>, Track, Nav, SearchText);

#[component]
pub(super) fn Card(listing: Signal<bool>, open: bool, onhide: EventHandler<()>) -> Element {
    let art = use_art()().map(|address| sized(&address, 128));
    let track = use_context::<Heard>().now.read().track.clone();
    rsx! {
        if let Some(src) = art.clone() {
            img { class: "glow", src: "{src}", alt: "", referrerpolicy: "no-referrer" }
        }
        div { class: "surface",
            match track.filter(|_| listing()) {
                Some(track) => rsx! { Lists { track, onback: move |()| listing.set(false) } },
                None => rsx! {
                    Head { art, onhide }
                    Transport {}
                    div { class: "divider" }
                    Menu { open, onlists: move |()| listing.set(true), onhide }
                },
            }
        }
    }
}

/// Cover, title and artist, the two names leading to their pages.
#[component]
fn Head(art: Option<String>, onhide: EventHandler<()>) -> Element {
    let Main(main) = use_context();
    let runtime = use_runtime();
    let nav = use_nav();
    let search = use_context::<SearchText>();
    let mut full = use_context::<Panels>().full;
    let now = use_context::<Heard>().now.read().clone();
    let has = now.track.is_some();
    let track = now.track.clone();
    let go = use_callback(move |page: Page| {
        let Some(track) = track.clone() else { return };
        onhide.call(());
        come_forward(&main);
        full.set(false);
        page(runtime.clone(), track, nav, search);
    });
    let title = if has { now.title() } else { "Ciel".to_owned() };
    let artist = match has {
        true => now.artist(),
        false => tr("Nothing playing").to_owned(),
    };
    rsx! {
        div { class: "header",
            button { class: "art-wrap", disabled: !has, "aria-label": tr("Open album"),
                onclick: move |_| go.call(open_album),
                Lines { d: NOTE, size: 18 }
                if let Some(src) = art {
                    img { class: "art-img", src: "{src}", alt: "", referrerpolicy: "no-referrer" }
                }
            }
            div { class: "meta",
                button { class: "title", disabled: !has, onclick: move |_| go.call(open_album), "{title}" }
                if !artist.is_empty() {
                    button { class: "artist", disabled: !has, onclick: move |_| go.call(open_artist), "{artist}" }
                }
            }
            if has {
                div { class: if now.playing { "eq" } else { "eq paused" }, "aria-hidden": "true",
                    span {}
                    span {}
                    span {}
                }
            }
        }
    }
}

#[component]
fn Transport() -> Element {
    let runtime = use_runtime();
    let heard = use_context::<Heard>();
    let now = heard.now.read().clone();
    let none = now.track.is_none();
    let (entries, at) = &*heard.queue.read();
    let has_next = at + 1 < entries.len() || now.repeat == Repeat::All;
    let repeat = match now.repeat {
        Repeat::Off => tr("Repeat"),
        Repeat::All => tr("Repeat All"),
        Repeat::One => tr("Repeat One"),
    };
    let [mixing, back, pausing, ahead, looping] = [(); 5].map(|()| runtime.clone());
    rsx! {
        div { class: "transport",
            button { class: if now.shuffle { "icon-btn active" } else { "icon-btn" },
                title: tr("Shuffle"), "aria-label": tr("Shuffle"), "aria-pressed": "{now.shuffle}",
                onclick: move |_| mixing.toggle_shuffle(),
                Solid { d: SHUFFLE }
            }
            button { class: "icon-btn", title: tr("Previous"), "aria-label": tr("Previous"), disabled: none,
                onclick: move |_| back.back(),
                Solid { d: NEXT, mirrored: true }
            }
            button { class: "play-btn", disabled: none,
                title: if now.playing { tr("Pause") } else { tr("Play") },
                "aria-label": if now.playing { tr("Pause") } else { tr("Play") },
                onclick: move |_| pausing.player().play_pause(),
                Solid { d: if now.playing { PAUSE } else { PLAY }, size: 28 }
            }
            button { class: "icon-btn", title: tr("Next"), "aria-label": tr("Next"), disabled: !has_next,
                onclick: move |_| ahead.next(),
                Solid { d: NEXT }
            }
            button { class: if now.repeat == Repeat::Off { "icon-btn" } else { "icon-btn active" },
                title: repeat, "aria-label": repeat,
                onclick: move |_| looping.cycle_repeat(),
                Solid { d: if now.repeat == Repeat::One { REPEAT_ONE } else { REPEAT } }
            }
        }
    }
}

#[component]
fn Menu(open: bool, onlists: EventHandler<()>, onhide: EventHandler<()>) -> Element {
    let Main(main) = use_context();
    let runtime = use_runtime();
    let now = use_context::<Heard>().now.read().clone();
    let account = runtime.online().cookies().is_some();
    let youtube = now
        .track
        .as_ref()
        .is_some_and(|t| local::is_youtube(&t.video_id));
    // Signed in, likes and playlists are YouTube Music's; signed out, this computer's.
    let kept = now.track.clone().filter(|_| !account || youtube);
    let seed = now.track.clone().filter(|_| youtube);
    let [radio, mute] = [(); 2].map(|()| runtime.clone());
    rsx! {
        div { class: "menu",
            match kept.clone() {
                Some(track) => rsx! { Like { key: "{track.video_id}", track } },
                None => rsx! {
                    button { class: "menu-item", disabled: true,
                        Solid { d: STAR, view: "0 0 64 64", size: 15 }
                        span { {tr("Like")} }
                    }
                },
            }
            button { class: "menu-item", disabled: kept.is_none(), onclick: move |_| onlists.call(()),
                Lines { d: ADD_TO_LIST, width: "1.85" }
                span { {tr("Add to playlist")} }
                Lines { d: ON, class: "chev", size: 14 }
            }
            button { class: if now.radio { "menu-item radio-on" } else { "menu-item" },
                disabled: seed.is_none(), "aria-pressed": "{now.radio}",
                onclick: move |_| {
                    if now.radio {
                        radio.player().edit(|queue, _| {
                            queue.stop_radio();
                            Move::Stay
                        });
                    } else if let Some(track) = seed.clone() {
                        radio.player().start_radio(track);
                    }
                },
                Lines { d: RADIO, width: "1.85" }
                span { {tr("Start radio")} }
            }
            button { class: if now.muted { "menu-item muted-on" } else { "menu-item" },
                onclick: move |_| mute.player().mute(),
                Lines { d: if now.muted { MUTED } else { SOUND } }
                span { if now.muted { {tr("Unmute")} } else { {tr("Mute")} } }
                if now.muted {
                    span { class: "badge", {tr("Muted")} }
                }
            }
            button { class: "menu-item",
                onclick: move |_| {
                    onhide.call(());
                    match open {
                        true => main.window.set_visible(false),
                        false => come_forward(&main),
                    }
                },
                Lines { d: if open { HIDE } else { OPEN }, framed: true }
                span { if open { {tr("Minimize to Tray")} } else { {tr("Open Ciel")} } }
            }
            div { class: "menu-sep" }
            button { class: "menu-item danger", onclick: move |_| quit(),
                Lines { d: QUIT }
                span { {tr("Quit Ciel")} }
            }
        }
    }
}

#[component]
fn Like(track: Track) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let changed = use_context::<SavedChanged>().0;
    let fetched = use_liked(&track);
    let liked = fetched() == Some(Some(true));
    rsx! {
        button { class: if liked { "menu-item liked-on" } else { "menu-item" },
            disabled: fetched().is_none(), "aria-pressed": "{liked}",
            onclick: move |_| toggle_like(runtime.clone(), track.clone(), liked, toasts, changed),
            Solid { d: if liked { STAR_FILLED } else { STAR }, view: "0 0 64 64", size: 15 }
            span { if liked { {tr("Unlike")} } else { {tr("Like")} } }
        }
    }
}
