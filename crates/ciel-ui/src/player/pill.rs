//! The floating player bar.

use ciel_core::{model::Track, player::Repeat};
use dioxus::prelude::*;

use super::{
    buttons::{Actions, PlayGlyph, SeekInput, Turns, minutes_seconds, turns},
    lcd::use_art,
    sheen::{Sheen, use_sheen},
};
use crate::i18n::tr;
use crate::{
    icons::Icon,
    nav::{Route, use_nav},
    panel::Panels,
    player::{
        badge::QualityBadge,
        video::{Surface, Video},
    },
    state::{Heard, use_runtime},
    style,
    ui::controls::{AiBadge, ExplicitBadge},
};

const DOCK: &str = "pointer-events-none absolute right-0 bottom-(--player-bottom-offset) left-(--web-navigation-width) z-[calc(var(--z-web-chrome)-1)] flex justify-center px-5 duration-(--duration-panel) ease-panel min-[1280px]:transition-transform min-[1280px]:will-change-transform min-[1280px]:data-[panel-open=true]:-translate-x-[calc(var(--side-panel-width)/2)] max-[1279px]:transition-[padding-inline-end] max-[1279px]:data-[panel-open=true]:pe-[calc(var(--side-panel-width)+20px)] max-sm:hidden";

const TOGGLE: &str = "grid place-items-center rounded-[6px] transition-colors disabled:opacity-40 size-7 text-secondary hover:text-primary aria-pressed:bg-quinary aria-pressed:text-primary";
const TRANSPORT: &str = "grid place-items-center rounded-[6px] transition-colors disabled:opacity-40 size-7 text-primary";

const LINK: &str = "cursor-pointer text-start hover:underline focus-visible:underline";

#[component]
pub fn PlayerBar() -> Element {
    let panels = use_context::<Panels>();
    let playing = use_context::<Heard>().now.read().track.is_some();
    let mut full = panels.full;
    let cursor = if playing { "cursor-pointer" } else { "" };
    rsx! {
        div { class: DOCK, "data-panel-open": "{(panels.side)().is_some()}",
            div { class: "relative h-(--player-pill-height) w-[min(760px,100%)] rounded-pill",
                div {
                    class: "glass-pill group/pill relative size-full rounded-pill px-4 pointer-events-auto visible {cursor}",
                    role: "region",
                    "aria-label": tr("Player"),
                    "data-player-pill": "true",
                    onclick: move |_| {
                        if playing {
                            full.set(true);
                        }
                    },
                    div { class: "grid size-full grid-cols-[184px_minmax(180px,427px)_minmax(57px,auto)] items-center",
                        Transport {}
                        div { class: "h-full min-w-0 px-4", Lcd {} }
                        Actions {}
                    }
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
    let Turns {
        none,
        has_next,
        repeat,
        repeat_symbol,
        play,
    } = turns(&heard);
    let [shuffling, going_back, playing, going_on, repeating] = [(); 5].map(|()| runtime.clone());
    rsx! {
        div {
            "data-pill-transport": "true",
            class: "mr-2 flex items-center justify-between",
            onclick: move |event| event.stop_propagation(),
            button {
                class: TOGGLE,
                "aria-label": tr("Shuffle"),
                "aria-pressed": "{now.shuffle}",
                onclick: move |_| shuffling.toggle_shuffle(),
                Icon { name: "Shuffle", size: 28 }
            }
            div { class: "flex items-center gap-1.5",
                button {
                    class: TRANSPORT,
                    disabled: none,
                    "aria-label": tr("Previous"),
                    onclick: move |_| going_back.back(),
                    Icon { name: "BackwardEndFill", size: 26 }
                }
                button {
                    class: TRANSPORT,
                    disabled: none,
                    "aria-label": play,
                    onclick: move |_| playing.player().play_pause(),
                    PlayGlyph { size: 28, loader: 22 }
                }
                button {
                    class: TRANSPORT,
                    disabled: none || !has_next,
                    "aria-label": tr("Next"),
                    onclick: move |_| going_on.next(),
                    Icon { name: "ForwardEndFill", size: 26 }
                }
            }
            button {
                class: TOGGLE,
                "aria-label": repeat,
                "aria-pressed": "{now.repeat != Repeat::Off}",
                onclick: move |_| repeating.cycle_repeat(),
                Icon { name: repeat_symbol, size: 28 }
            }
        }
    }
}

/// The artists, each its own link to that artist's page.
#[component]
fn Credits(track: Track) -> Element {
    let nav = use_nav();
    if track.artists.is_empty() {
        return rsx! { {track.artist_line()} };
    }
    rsx! {
        for (at, artist) in track.artists.iter().cloned().enumerate() {
            if at > 0 {
                ", "
            }
            if let Some(id) = artist.id {
                a {
                    key: "{at}",
                    class: LINK,
                    tabindex: "0",
                    onclick: move |event| {
                        event.stop_propagation();
                        nav.go(Route::Artist(id.clone()));
                    },
                    "{artist.name}"
                }
            } else {
                "{artist.name}"
            }
        }
    }
}

/// The now-playing tile inside the pill.
#[component]
fn Lcd() -> Element {
    let nav = use_nav();
    let mut full = use_context::<Panels>().full;
    let art = use_art();
    let videos = use_context::<Video>();
    let now = use_context::<Heard>().now.read().clone();
    let Some(track) = now.track else {
        return rsx! {
            div { class: "grid h-full place-items-center text-tertiary",
                img { src: "{*style::LOGO}", width: "26", height: "26", alt: "", class: "ciel-logo opacity-40" }
            }
        };
    };
    let album = track.album.as_ref().and_then(|album| album.id.clone());
    // The full-screen player has the picture while it is open.
    let video = videos.of(&track.video_id).is_some() && !full();
    let (columns, size) = match video {
        true => ("grid-cols-[60px_minmax(0,1fr)]", "w-[60px] bg-black"),
        false => ("grid-cols-[34px_minmax(0,1fr)]", "w-[34px]"),
    };
    rsx! {
        div { class: "group/lcd relative grid h-full items-center gap-x-2 pb-1.5 {columns}",
            button {
                "data-pill-artwork": "true",
                class: "group/art relative block h-[34px] overflow-hidden rounded-[6px] bg-joe p-0 transition-[filter,opacity] {size}",
                "aria-label": tr("Open full screen player"),
                onclick: move |event| {
                    event.stop_propagation();
                    full.set(true);
                },
                if let Some(address) = art() {
                    img {
                        key: "{address}",
                        src: "{address}",
                        alt: "",
                        referrerpolicy: "no-referrer",
                        decoding: "async",
                        class: "size-full object-cover",
                    }
                }
                if video {
                    Surface { id: track.video_id.clone(), mini: true, class: "absolute inset-0 block size-full object-cover" }
                }
                span {
                    class: "absolute inset-0 grid place-items-center bg-[rgb(0_0_0/0.5)] text-white opacity-0 transition-opacity duration-200 group-hover/pill:opacity-100 group-focus-visible/art:opacity-100",
                    "aria-hidden": "true",
                    Icon { name: "ArrowUpLeftAndArrowDownRight", size: 14 }
                }
            }
            div { class: "flex min-w-0 flex-col transition-[filter,opacity] group-has-[[data-scrubber]:hover]/lcd:opacity-30 group-has-[[data-scrubber]:hover]/lcd:blur-[3px] group-has-[[data-dragging]]/lcd:opacity-30 group-has-[[data-dragging]]/lcd:blur-[3px]",
                div { class: "flex min-w-0 items-center",
                    if let Some(id) = album {
                        a {
                            class: "min-w-0 max-w-full self-start truncate type-body-emphasized {LINK}",
                            tabindex: "0",
                            onclick: move |event| {
                                event.stop_propagation();
                                nav.go(Route::Album(id.clone()));
                            },
                            "{track.title}"
                        }
                    } else {
                        span { class: "min-w-0 max-w-full self-start truncate type-body-emphasized", "{track.title}" }
                    }
                    if track.explicit {
                        ExplicitBadge { size: 11 }
                    }
                    AiBadge { id: track.video_id.clone(), title: track.title.clone(), names: track.artist_line() }
                    QualityBadge { compact: true, class: "ml-1.5" }
                }
                if let Some(problem) = now.problem {
                    span { class: "truncate type-callout-medium text-key", role: "alert", "{problem}" }
                } else {
                    span { class: "truncate type-callout-medium text-secondary",
                        Credits { track: track }
                    }
                }
            }
            Progress {}
        }
    }
}

/// The line under the tile: hover shows the times, drag to seek.
#[component]
fn Progress() -> Element {
    let now = use_context::<Heard>().now.read().clone();
    let dragging = use_signal(|| None::<u32>);
    let at = dragging().unwrap_or(now.position);
    let done = f64::from(at.min(now.duration)) / f64::from(now.duration.max(1));
    let sheen = use_sheen(now.switching);
    let fill = if sheen { "opacity-0" } else { "opacity-100" };
    let time = "pointer-events-none absolute bottom-[11px] type-[600_11px/13px] tabular-nums text-primary opacity-0 transition-opacity group-hover/scrub:opacity-100 group-data-dragging/scrub:opacity-100";
    rsx! {
        div {
            class: "group/scrub absolute inset-x-0 bottom-0 h-3.5 cursor-pointer touch-none",
            "data-scrubber": "true",
            "data-dragging": dragging().is_some().then_some("true"),
            onclick: move |event| event.stop_propagation(),
            span { class: "{time} left-0", "{minutes_seconds(at)}" }
            span { class: "{time} right-0", "-{minutes_seconds(now.duration.saturating_sub(at))}" }
            div {
                class: "absolute inset-x-0 bottom-1.5 h-1 overflow-hidden rounded-pill bg-quaternary transition-[height,bottom] duration-120 ease-in-out group-hover/scrub:bottom-1 group-hover/scrub:h-2 group-data-dragging/scrub:bottom-1 group-data-dragging/scrub:h-2 motion-reduce:transition-none",
                "aria-hidden": "true",
                div { class: "size-full transition-opacity duration-[450ms] ease-[cubic-bezier(.42,0,.58,1)] {fill}",
                    div {
                        class: "relative size-full origin-left bg-secondary",
                        style: "transform: scaleX({done})",
                    }
                }
                Sheen { visible: sheen }
            }
            SeekInput { dragging, at, duration: now.duration }
        }
    }
}
