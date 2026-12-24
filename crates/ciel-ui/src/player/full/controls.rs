//! The seek bar and playback buttons of the full-screen player.

use ciel_core::player::Repeat;
use dioxus::prelude::*;

use crate::i18n::tr;
use crate::{
    icons::Icon,
    panel::{Panels, Side},
    player::{
        badge::QualityBadge,
        buttons::{GRACE, PlayGlyph, SeekInput, Turns, Volume, minutes_seconds, turns},
        mix::MixOpen,
        sheen::{Sheen, use_sheen},
    },
    state::{Heard, use_runtime},
};

const BUTTON: &str = "grid place-items-center rounded-full transition-[background-color,scale] duration-100 ease-in-out enabled:hover:bg-quinary enabled:active:scale-90 disabled:opacity-40";
const TOGGLE: &str = "size-9 text-tertiary aria-pressed:bg-quinary aria-pressed:text-primary";
const SKIP: &str = "size-12 text-primary";

/// Gets thicker on hover, with the times at the ends and the quality between.
#[component]
pub(super) fn Scrubber() -> Element {
    let now = use_context::<Heard>().now.read().clone();
    let dragging = use_signal(|| None::<u32>);
    let MixOpen(mut mix) = use_context();
    let at = dragging().unwrap_or(now.position).min(now.duration);
    let length = f64::from(now.duration.max(1));
    let done = f64::from(at) / length;
    // The part the next AutoMix will cover, until it starts.
    let window = now.mix_window.filter(|_| now.duration > 0);
    let ahead = u8::from(!now.mixing);
    let window =
        window.map(|(from, to)| (from / length * 100.0, (to - from).max(0.0) / length * 100.0));
    let sheen = use_sheen(now.switching);
    let fill = if sheen { "opacity-0" } else { "opacity-100" };
    rsx! {
        div { class: "group/scrub", "data-dragging": dragging().is_some().then_some("true"),
            div { class: "group/hit relative flex h-4 cursor-pointer touch-none items-center",
                div { class: "relative h-1 flex-1 overflow-hidden rounded-pill bg-quaternary transition-[height] duration-120 ease-in-out group-hover/hit:h-2 group-data-dragging/scrub:h-2",
                    "aria-hidden": "true",
                    if let Some((left, width)) = window {
                        div { class: "pointer-events-none absolute inset-y-0 transition-opacity duration-500", style: "left: {left}%; width: {width}%; opacity: {ahead}",
                            div { class: "size-full bg-tertiary",
                                style: "mask-image: linear-gradient(to right, transparent, #000 30%, #000 70%, transparent)",
                            }
                        }
                    }
                    div { class: "size-full transition-opacity duration-[450ms] ease-[cubic-bezier(.42,0,.58,1)] {fill}",
                        div { class: "relative size-full origin-left bg-secondary transition-[background-color] duration-120 ease-in-out group-hover/hit:bg-primary group-data-dragging/scrub:bg-primary",
                            style: "transform: scaleX({done})",
                        }
                    }
                    Sheen { visible: sheen }
                }
                SeekInput { dragging, at, duration: now.duration }
            }
            div { class: "relative mt-0.5 flex justify-between type-[500_11px/14px] tabular-nums text-tertiary",
                span { "{minutes_seconds(at)}" }
                span { class: "pointer-events-none absolute inset-x-0 flex justify-center", QualityBadge {} }
                if now.mixing {
                    button {
                        r#type: "button",
                        class: "pointer-events-auto absolute left-1/2 -translate-x-1/2 cursor-pointer text-secondary focus-visible:outline-none",
                        "aria-label": tr("Open Automix overview"),
                        onclick: move |event| {
                            event.stop_propagation();
                            mix.set(true);
                        },
                        {tr("Mixing")}
                    }
                }
                span { "-{minutes_seconds(now.duration.saturating_sub(at))}" }
            }
        }
    }
}

/// Lyrics, shuffle, previous, play or pause, next, repeat and Up Next, with the volume
/// under that last one and whatever `children` puts under the first.
#[component]
pub(super) fn Transport(chrome: &'static str, children: Element) -> Element {
    let panels = use_context::<Panels>();
    let side = (panels.side)();
    let lyrics = side == Some(Side::Lyrics);
    let bubble = match lyrics {
        true => "QuoteBubbleFill",
        false => "QuoteBubble",
    };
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
        div { class: "relative flex h-13 w-full items-center justify-between",
            button { class: "{chrome} aria-pressed:text-primary", "aria-label": tr("Lyrics"), "aria-pressed": "{lyrics}",
                onclick: move |_| panels.toggle(Side::Lyrics),
                Icon { name: bubble, size: 18 }
            }
            button { class: "{BUTTON} {TOGGLE}", "aria-label": tr("Shuffle"), "aria-pressed": "{now.shuffle}",
                onclick: move |_| shuffling.toggle_shuffle(),
                Icon { name: "Shuffle", size: 30 }
            }
            button { class: "{BUTTON} {SKIP}", disabled: none, "aria-label": tr("Previous"),
                onclick: move |_| going_back.back(),
                Icon { name: "BackwardEndFill", size: 40 }
            }
            button { class: "{BUTTON} size-14 text-primary", disabled: none, "aria-label": play,
                onclick: move |_| playing.player().play_pause(),
                PlayGlyph { size: 48, loader: 30 }
            }
            button { class: "{BUTTON} {SKIP}", disabled: none || !has_next, "aria-label": tr("Next"),
                onclick: move |_| going_on.next(),
                Icon { name: "ForwardEndFill", size: 40 }
            }
            button { class: "{BUTTON} {TOGGLE}", "aria-label": repeat, "aria-pressed": "{now.repeat != Repeat::Off}",
                onclick: move |_| repeating.cycle_repeat(),
                Icon { name: repeat_symbol, size: 30 }
            }
            button { class: "{chrome} aria-pressed:text-primary", "aria-label": tr("Up Next"), "aria-pressed": "{side == Some(Side::UpNext)}",
                onclick: move |_| panels.toggle(Side::UpNext),
                Icon { name: "ListBullet", size: 18 }
            }
            Level { chrome }
            {children}
        }
    }
}

/// Under Lyrics: switches between the cover and the song's music video.
#[component]
pub(super) fn Film(
    chrome: &'static str,
    song: String,
    video: bool,
    watched: Signal<Option<String>>,
) -> Element {
    let symbol = if video { "Photo" } else { "Film" };
    rsx! {
        button { class: "{chrome} absolute top-full left-0 z-3",
            "aria-label": if video { tr("Show artwork") } else { tr("Show music video") },
            "aria-pressed": "{video}",
            onclick: move |_| watched.set((!video).then(|| song.clone())),
            Icon { name: symbol, size: 18 }
        }
    }
}

/// The volume, whose level slides out to its left.
#[component]
fn Level(chrome: &'static str) -> Element {
    let mut open = use_signal(|| false);
    let mut leaving = use_signal(|| 0_u32);
    rsx! {
        div { class: "group/actions absolute top-full right-0 z-3 [--volume-gap:36px]",
            "data-volume-open": open().then_some("true"),
            onmouseenter: move |_| leaving += 1,
            onmouseleave: move |_| {
                leaving += 1;
                let asked = *leaving.peek();
                spawn(async move {
                    tokio::time::sleep(GRACE).await;
                    if *leaving.peek() == asked {
                        open.set(false);
                    }
                });
            },
            div { class: "relative", Volume { open, class: chrome, size: 18 } }
        }
    }
}
