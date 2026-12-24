//! Settings › Playback.

mod exclusive;

use dioxus::prelude::*;

use super::{
    kit::{
        CONTROL_ROW, FOOTER, Frame, GROUP, HEADING, ROW_DETAIL, ROW_ICON, ROW_TEXT, Stored, Toggle,
    },
    models::ModelRow,
};
use crate::i18n::{fill, tr};
use crate::{
    icons::Icon,
    state::{Heard, use_runtime},
    ui::{
        automix::{TurnOn, use_turn_on_automix},
        form::Select,
    },
};

/// How many bars AutoMix may blend over.
const BLENDS: [u32; 4] = [4, 8, 16, 32];
/// Crossfade lengths to choose from, in seconds.
const FADES: [u32; 5] = [0, 3, 6, 9, 12];
const HELD: &str = "cursor-not-allowed opacity-50 hover:bg-transparent";

#[component]
pub fn Playback() -> Element {
    let runtime = use_runtime();
    let now = use_context::<Heard>().now.read().clone();
    let TurnOn { turn_on, dialog } = use_turn_on_automix();
    // In a Listen Together party, songs always change with a straight cut.
    let in_party = use_hook(|| runtime.party().watch().borrow().code.is_some());
    let held = if in_party { HELD } else { "" };
    let fade = now.crossfade.round();
    let choice = fade.to_string();
    let mut fades: Vec<(String, String)> = FADES
        .iter()
        .map(|&seconds| match seconds {
            0 => ("0".to_owned(), tr("Off").to_owned()),
            _ => (
                seconds.to_string(),
                fill("{seconds} seconds", &[("seconds", &seconds)]),
            ),
        })
        .collect();
    // A crossfade length set elsewhere still shows as itself.
    if !fades.iter().any(|(value, _)| *value == choice) {
        fades.push((choice.clone(), fill("{fade} seconds", &[("fade", &fade)])));
    }
    // 0 is the automatic length.
    let bars: Vec<(String, String)> = std::iter::once(("0".to_owned(), tr("Automatic").to_owned()))
        .chain(BLENDS.iter().map(|&bars| {
            (
                bars.to_string(),
                fill("Up to {bars} bars", &[("bars", &bars)]),
            )
        }))
        .collect();
    let [endless, mixing, fading, blending] = [(); 4].map(|()| runtime.clone());
    rsx! {
        Frame { title: tr("Playback"),
            section { class: GROUP,
                Toggle {
                    label: "AutoPlay",
                    detail: tr("When the queue ends, keep playing similar music."),
                    icon: "MusicNoteList",
                    checked: now.autoplay,
                    onchange: move |_| endless.toggle_autoplay(),
                }
                Toggle {
                    label: tr("Automix"),
                    detail: tr("Blends songs on the beat, matching tempo and key. Based on AutoMix by David Finnegan (AGPL-3.0)."),
                    icon: "Waveform",
                    checked: now.automix,
                    disabled: in_party,
                    onchange: move |on| match on {
                        true => turn_on.call(()),
                        false => mixing.player().set_automix(false),
                    },
                }
                {dialog}
                // Automix takes the plain fade's place.
                if !now.automix {
                    label { class: "{CONTROL_ROW} {held}",
                        span { class: ROW_ICON, "aria-hidden": "true", Icon { name: "Waveform", size: 18 } }
                        span { class: ROW_TEXT,
                            span { {tr("Crossfade")} }
                            if in_party {
                                span { class: ROW_DETAIL, {tr("Off during a Listen Together party, so everyone changes track together")} }
                            }
                        }
                        Select {
                            label: tr("Crossfade"),
                            value: choice,
                            options: fades,
                            disabled: in_party,
                            onchange: move |value: String| {
                                if let Ok(seconds) = value.parse() {
                                    fading.player().set_crossfade(seconds);
                                }
                            },
                        }
                    }
                }
                if now.automix {
                    label { class: "{CONTROL_ROW} {held}",
                        span { class: ROW_ICON, "aria-hidden": "true", Icon { name: "Waveform", size: 18 } }
                        span { class: ROW_TEXT,
                            span { {tr("Blend Length")} }
                            if in_party {
                                span { class: ROW_DETAIL, {tr("Resumes when you leave the party")} }
                            }
                        }
                        Select {
                            label: tr("Blend Length"),
                            value: now.automix_bars.to_string(),
                            options: bars,
                            disabled: in_party,
                            onchange: move |value: String| {
                                if let Ok(bars) = value.parse() {
                                    blending.player().set_automix_bars(bars);
                                }
                            },
                        }
                    }
                }
                Stored {
                    name: "showNerdStats",
                    label: tr("Show Stats for Nerds"),
                    detail: tr("Shows the audio format and Automix activity in the full-screen player."),
                    icon: "GaugeWithNeedle",
                }
                Stored {
                    name: "syncSong",
                    label: tr("Sync Song"),
                    detail: tr("Sync your song across Desktop and Mobile Application logged in with same Account"),
                    icon: "Desktopcomputer",
                    otherwise: true,
                }
            }
            if cfg!(windows) {
                exclusive::Exclusive {}
            }
            h2 { class: HEADING, "Automix & Karaoke Models" }
            section { class: GROUP,
                // Beats, voice and stems.
                for at in 0..3 {
                    ModelRow { key: "{at}", at }
                }
            }
            p { class: FOOTER, "Each downloads by itself the first time it is needed." }
        }
    }
}
