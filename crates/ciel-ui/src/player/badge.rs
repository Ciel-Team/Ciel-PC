//! The quality badge: the full label under the seek bar in full screen, or a small mark
//! in the mini player. Clicking opens the Audio Pipeline.

use ciel_runtime::player::read_exclusive;
use dioxus::prelude::*;

use super::pipeline::{PipelineOpen, Quality, facts, quality};
use crate::i18n::{fill, tr};
use crate::{
    icons::Icon,
    state::{Heard, use_runtime},
    ui::lossless::LosslessWave,
};

const DOLBY: &str = "M12.882,9.987 L25.264,9.987 C38.156,9.987 48.932,22.857 48.932,38.151 C48.935,53.883 38.156,66.612 25.264,66.612 L12.882,66.612 L12.882,9.987 z M83.688,9.987 L96.17,9.987 L96.17,66.612 L83.688,66.612 C70.79,66.612 60.017,53.883 60.017,38.151 C60.017,22.857 70.79,9.987 83.688,9.987 z";
const BIT_PERFECT: &str = "M1.5 6H4.2L6.3 1.7L9.5 10.3L12.7 1.7L14.8 6H18.5";
/// The white shine across a confirmed badge's text.
const SHINE: &str = "background-image: linear-gradient(90deg, rgb(255 255 255 / 0.55) 0%, rgb(255 255 255 / 0.55) 40%, rgb(255 255 255) 50%, rgb(255 255 255 / 0.55) 60%, rgb(255 255 255 / 0.55) 100%); background-size: 200% 100%; background-clip: text; -webkit-background-clip: text; color: transparent";

/// Nothing while two songs are heard at once, or when the stream is nothing to call out.
#[component]
pub fn QualityBadge(
    #[props(default)] compact: bool,
    #[props(default)] class: &'static str,
) -> Element {
    let runtime = use_runtime();
    let now = use_context::<Heard>().now.read().clone();
    let PipelineOpen(mut open) = use_context();
    let output = runtime.player().output.get();
    let bit_perfect = !now.mixing && output.starts_with("Active");
    let called = facts(&now.stream)
        .and_then(|stream| quality(&stream))
        .filter(|_| !now.mixing);
    let song = now.track.map(|track| track.video_id).unwrap_or_default();
    // Show that a better copy is being searched, unless it is already lossless.
    let lossless = matches!(
        called,
        Some(Quality::Lossless | Quality::HiRes | Quality::Dolby)
    );
    let upgrading = !now.mixing && !lossless && runtime.online().upgrading(&song);
    if called.is_none() && !bit_perfect && !upgrading {
        return rsx! {};
    }
    let wave = upgrading && !bit_perfect;
    let confirmed = bit_perfect || (!wave && called != Some(Quality::High));
    let exclusive = wave && read_exclusive(&runtime.online().store());
    let label = match called {
        _ if bit_perfect => "Bit-Perfect",
        _ if exclusive => tr("Upgrading To Bit-Perfect"),
        _ if wave => tr("Upgrading quality"),
        Some(quality) => quality.label(),
        None => "",
    };
    let tone = match (compact, confirmed || wave) {
        (true, true) => "text-primary/75",
        (true, false) => "text-secondary",
        (false, true) => "text-white/75",
        (false, false) => "text-white/45",
    };
    let waiting = match wave {
        true => "text-white/55 animate-badge-pulse",
        false => "text-white/45",
    };
    let glyph = match called {
        _ if bit_perfect => rsx! {
            // Animates in once per song.
            svg { key: "{song}", view_box: "0 0 20 12", width: "17", height: "11", fill: "none", "aria-hidden": "true", class: "overflow-visible {tone}",
                g { class: "animate-bitperfect-bloom motion-reduce:animate-none", style: "transform-box: fill-box; transform-origin: center",
                    path { d: BIT_PERFECT, stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round", "pathLength": "1", "stroke-dasharray": "1", class: "animate-bitperfect-resolve motion-reduce:animate-none" }
                }
            }
        },
        _ if exclusive => rsx! {
            svg { view_box: "0 0 20 12", width: "17", height: "11", fill: "none", "aria-hidden": "true", class: "overflow-visible {tone}",
                path { d: BIT_PERFECT, stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round", "pathLength": "1", "stroke-dasharray": "0.72 1.28", class: "animate-bitperfect-wave motion-reduce:animate-none" }
            }
        },
        Some(Quality::Dolby) if !wave => rsx! {
            // The fill sits on the picture and "data-symbol" marks it, so Tint icons reaches it.
            svg { view_box: "12.882 9.987 83.288 56.625", width: "13", height: "9", fill: "currentColor", "data-symbol": "brand", "aria-hidden": "true", class: "animate-enter motion-reduce:animate-none {tone}",
                path { d: DOLBY }
            }
        },
        Some(Quality::High) if !wave => rsx! {
            Icon { name: "Headphones", size: 12, class: "animate-enter motion-reduce:animate-none {tone}" }
        },
        _ => rsx! {
            span { class: "flex {tone}", LosslessWave { animated: wave, song: song } }
        },
    };
    let title = match bit_perfect {
        true => {
            let device = output.strip_prefix("Active: ").unwrap_or_default();
            let device = device.rsplit_once(" · ").map_or("", |(device, _)| device);
            fill(
                "Bit-Perfect · WASAPI Exclusive ({device}) — Audio Pipeline",
                &[("device", &device)],
            )
        }
        false => fill("{label} — Audio Pipeline", &[("label", &label)]),
    };
    let shape = match compact {
        true => {
            "pointer-events-auto inline-flex shrink-0 animate-enter motion-reduce:animate-none cursor-pointer items-center rounded-xs transition-opacity hover:opacity-80 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-white/40 active:scale-95"
        }
        false => {
            "pointer-events-auto inline-flex animate-enter motion-reduce:animate-none cursor-pointer items-center gap-1 rounded-xs whitespace-nowrap transition-opacity hover:opacity-80 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-white/40 active:scale-[0.98]"
        }
    };
    rsx! {
        button {
            r#type: "button",
            class: "{shape} {class}",
            title: "{title}",
            "aria-label": "{title}",
            "aria-haspopup": "dialog",
            onclick: move |event| {
                event.stop_propagation();
                open.set(true);
            },
            {glyph}
            if !compact {
                span { key: "{label}", class: "inline-block animate-morph motion-reduce:animate-none",
                    if confirmed {
                        span { class: "animate-badge-shine", style: SHINE, "{label}" }
                    } else {
                        span { class: waiting, "{label}" }
                    }
                }
            }
        }
    }
}
