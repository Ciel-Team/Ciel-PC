//! Karaoke above the lyrics: a microphone button, then a slider for how much of the
//! original voice stays. Only for word-timed lyrics.

use dioxus::prelude::*;

use crate::i18n::tr;
use crate::{
    icons::Icon,
    state::{Heard, use_runtime},
    ui::controls::LevelSlider,
};

#[component]
pub fn KaraokeControl() -> Element {
    let runtime = use_runtime();
    let now = use_context::<Heard>().now.read().clone();
    let (on, preparing) = (now.karaoke, now.karaoke_status == "preparing");
    let label = match (on, preparing) {
        (true, true) => tr("Getting the vocals ready"),
        (true, false) => tr("Stop singing along"),
        _ => tr("Sing along: turn the vocals down"),
    };
    let [level, switch] = [(); 2].map(|()| runtime.clone());
    rsx! {
        div { class: "flex items-center gap-1.5",
            if on {
                LevelSlider {
                    class: "w-20",
                    min: 0.0,
                    max: 1.0,
                    step: 0.01,
                    value: now.karaoke_level,
                    label: tr("Vocal level"),
                    onchange: move |to| level.player().set_karaoke_level(to),
                }
            }
            button {
                class: "grid size-7 place-items-center rounded-[8px] text-secondary hover:bg-quinary aria-pressed:text-key",
                "aria-pressed": "{on}",
                "aria-label": label,
                onclick: move |_| switch.player().set_karaoke(!on),
                if on && preparing {
                    Icon { name: "CircleDotted", size: 15, class: "animate-spin" }
                } else {
                    Icon { name: "Microphone", size: 16 }
                }
            }
        }
    }
}

/// Shown under the header during Karaoke: why it cannot run, or that mixing is paused.
#[component]
pub fn KaraokeNote() -> Element {
    let now = use_context::<Heard>().now.read().clone();
    let mixing = now.automix || now.crossfade > 0.0;
    let note = match (now.karaoke, now.karaoke_status) {
        (false, _) => None,
        (true, "failed") => Some(tr("Karaoke couldn’t read this song.")),
        _ => mixing.then_some(tr("Automix and crossfade are paused while you sing.")),
    };
    rsx! {
        if let Some(note) = note {
            p { class: "px-6 pb-1 type-[400_12px/16px] text-secondary", role: "status", "{note}" }
        }
    }
}
