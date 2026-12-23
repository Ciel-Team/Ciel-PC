//! A light sweeping the seek bar while a song switches to or from its video.

use std::time::{Duration, Instant};

use dioxus::prelude::*;

/// Shortest time it stays up, so a quick switch still plays one whole sweep.
const HOLD: Duration = Duration::from_millis(600);
/// How long it takes to fade away.
const FADE: Duration = Duration::from_millis(450);

/// Whether the sheen is up.
pub(super) fn use_sheen(switching: bool) -> bool {
    let mut up = use_signal(|| false);
    let mut since = use_signal(Instant::now);
    use_effect(use_reactive!(|switching| {
        if switching {
            since.set(Instant::now());
            up.set(true);
        } else if *up.peek() {
            let started = *since.peek();
            spawn(async move {
                tokio::time::sleep(HOLD.saturating_sub(started.elapsed())).await;
                if *since.peek() == started {
                    up.set(false);
                }
            });
        }
    }));
    up()
}

/// Drawn over the seek bar and removed after fading, so it costs nothing when idle.
#[component]
pub(super) fn Sheen(visible: bool) -> Element {
    let mut there = use_signal(|| visible);
    use_effect(use_reactive!(|visible| {
        if visible {
            there.set(true);
        } else if *there.peek() {
            spawn(async move {
                tokio::time::sleep(FADE).await;
                there.set(false);
            });
        }
    }));
    if !there() {
        return rsx! {};
    }
    let shown = if visible { "opacity-100" } else { "opacity-0" };
    rsx! {
        div {
            "data-version-sheen": "true",
            class: "pointer-events-none absolute inset-0 overflow-hidden rounded-[inherit] text-primary transition-opacity duration-[450ms] ease-[cubic-bezier(.42,0,.58,1)] {shown}",
            "aria-hidden": "true",
            div { class: "size-full origin-left animate-scrubber-sheen-in motion-reduce:animate-none",
                div {
                    class: "h-full w-[34%] animate-scrubber-sheen motion-reduce:w-full motion-reduce:opacity-60 motion-reduce:animate-none",
                    style: "background: linear-gradient(to right, transparent, currentColor 50%, transparent)",
                }
            }
        }
    }
}
