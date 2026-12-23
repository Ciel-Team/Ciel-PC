//! What can be pressed: the buttons along the top, and the row along the bottom.

use ciel_core::choices::{IN_PARTY, on};
use ciel_runtime::replay::Heard;
use dioxus::prelude::*;
use serde_json::Value;

use super::sound::Sound;
use crate::i18n::{fill, tr};
use crate::{icons::Icon, state::use_runtime};

pub(super) const SOUND: &str = "replay-sound";
const BUTTON: &str =
    "grid size-[30px] place-items-center rounded-full bg-white/15 text-white hover:bg-white/25";

/// Sound on or off, pause, and close.
#[component]
pub(super) fn Top(sound: Signal<bool>, paused: Signal<bool>, onclose: EventHandler<()>) -> Element {
    let runtime = use_runtime();
    let in_party = on(&IN_PARTY);
    let speaker = if sound() && !in_party {
        "SpeakerWave2"
    } else {
        "SpeakerSlash"
    };
    let halt = if paused() { "PlayFill" } else { "PauseFill" };
    rsx! {
        div { class: "relative flex justify-end gap-1 pt-[10px]",
            button { class: BUTTON, disabled: in_party,
                "aria-label": if sound() { tr("Mute story sound") } else { tr("Enable story sound") },
                onclick: move |_| {
                    let on = !*sound.peek();
                    sound.set(on);
                    let mut store = runtime.online().store();
                    store.extension.set(SOUND, Value::from(if on { "on" } else { "off" }));
                    if let Err(problem) = store.extension.save() {
                        eprintln!("replay: {problem:#}");
                    }
                },
                Icon { name: speaker, size: 16 }
            }
            button { class: BUTTON, "aria-label": if paused() { tr("Resume story") } else { tr("Pause story") },
                onclick: move |_| paused.toggle(),
                Icon { name: halt, size: 16 }
            }
            button { class: BUTTON, "aria-label": tr("Close replay"), onclick: move |_| onclose.call(()),
                Icon { name: "Xmark", size: 20 }
            }
        }
    }
}

/// One bar a page: full behind, filling now, empty ahead.
#[component]
pub(super) fn Bars(at: usize, count: usize, progress: f64) -> Element {
    rsx! {
        div { class: "relative mt-[6px] flex gap-1", "aria-label": fill("Page {at_1} of {count}", &[("at_1", &(at + 1)), ("count", &count)]),
            for i in 0..count {
                span { key: "{i}", class: "h-[2.5px] flex-1 overflow-hidden rounded-pill bg-white/28",
                    span { class: "block h-full rounded-pill bg-white",
                        width: if i < at { "100%".to_owned() } else if i == at { format!("{}%", progress * 100.0) } else { "0%".to_owned() },
                    }
                }
            }
        }
    }
}

/// Page number, sound status and Share.
#[component]
pub(super) fn Bottom(
    at: usize,
    count: usize,
    /// The sound is wanted and allowed.
    audible: bool,
    playing: Sound,
    step: Callback<bool>,
    sharing: Signal<bool>,
    onclose: EventHandler<()>,
) -> Element {
    let Sound { heard, mut retry } = playing;
    let last = at == count - 1;
    rsx! {
        div { class: "relative flex items-center justify-end gap-2",
            div { class: "replay-wide-controls mr-auto items-center gap-2",
                button { r#type: "button", class: BUTTON, disabled: at == 0, "aria-label": tr("Previous Wrapped page"),
                    onclick: move |_| step.call(false),
                    Icon { name: "ChevronLeft", size: 18 }
                }
                span { class: "text-sm text-white/70", "{at + 1} / {count}" }
                button { r#type: "button", class: BUTTON, "aria-label": if last { tr("Finish Wrapped") } else { tr("Next Wrapped page") },
                    onclick: move |_| if last { onclose.call(()) } else { step.call(true) },
                    Icon { name: "ChevronRight", size: 18 }
                }
            }
            if heard() == Some(Heard::Loading) {
                span { role: "status", class: "text-xs text-white/80", {tr("Loading music…")} }
            }
            if heard() == Some(Heard::Failed) && audible {
                button { class: "rounded-pill bg-black/35 px-3 py-2 text-xs text-white", onclick: move |_| retry += 1, {tr("Retry sound")} }
            }
            button { class: "grid size-11 place-items-center rounded-full bg-white/20 hover:bg-white/30", "aria-label": tr("Share Wrapped"),
                onclick: move |_| sharing.set(true),
                Icon { name: "SquareAndArrowUp", size: 20 }
            }
        }
    }
}
