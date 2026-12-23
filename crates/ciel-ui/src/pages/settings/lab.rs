//! Settings › Audio Lab.

use ciel_audio::lab::{Equalizer, ROOMS, Settings, Spatial};
use dioxus::prelude::*;

use super::{
    curves::{Edit, EqCurve},
    kit::{FIRST_HEADING, FOOTER, Frame, GROUP, HEADING, SECONDARY_BUTTON, Toggle},
    tone::ToneBar,
};
use crate::{icons::Icon, state::use_runtime, ui::controls::LevelSlider};

/// A slider's name, range, step, how it reads the settings, writes them and shows them.
struct Spec {
    label: &'static str,
    range: (f64, f64, f64),
    get: fn(&Settings) -> f32,
    set: fn(&mut Settings, f32),
    shown: fn(f32) -> String,
}

fn percent(n: f32) -> String {
    format!("{}%", (n * 100.0).round())
}

fn whole_hz(n: f32) -> String {
    format!("{} Hz", n.round())
}

macro_rules! spec {
    ($label:expr, $field:ident, $range:expr, $shown:expr) => {
        Spec {
            label: $label,
            range: $range,
            get: |s| s.$field,
            set: |s, v| s.$field = v,
            shown: $shown,
        }
    };
}

const PART: (f64, f64, f64) = (0.0, 1.0, 0.01);

fn spatial_sliders(mode: Spatial) -> Vec<Spec> {
    let mut all = vec![spec!("Amount", spatial_amount, PART, percent)];
    match mode {
        Spatial::Widen => {}
        Spatial::Crossfeed => all.extend([
            spec!("Cutoff", crossfeed_cutoff, (300.0, 2000.0, 10.0), whole_hz),
            spec!("Feed", crossfeed_feed, (1.0, 15.0, 0.1), |n| format!(
                "{n:.1} dB"
            )),
        ]),
        Spatial::Speakers => all.push(spec!(
            "Speaker angle",
            speaker_angle,
            (5.0, 90.0, 1.0),
            |n| { format!("{}°", n.round()) }
        )),
    }
    all
}

fn orbit_sliders() -> Vec<Spec> {
    vec![
        spec!("Spin speed", eight_d_speed, (0.05, 0.5, 0.01), |n| format!(
            "{n:.2} Hz"
        )),
        spec!("How far it moves", eight_d_depth, PART, percent),
    ]
}

fn room_sliders() -> Vec<Spec> {
    vec![
        spec!("Mix", reverb_mix, PART, percent),
        spec!("Room size", reverb_room_size, PART, percent),
        spec!("Damping", reverb_damping, PART, percent),
        spec!("Wet level", reverb_wet, PART, percent),
        spec!("Dry level", reverb_dry, PART, percent),
        spec!("Stereo width", reverb_width, PART, percent),
        spec!(
            "Pre-delay",
            reverb_pre_delay,
            (0.0, 150.0, 1.0),
            |n| format!("{} ms", n.round())
        ),
        spec!("Low cut", reverb_low_cut, (10.0, 2000.0, 10.0), whole_hz),
    ]
}

fn sliders(specs: Vec<Spec>, lab: &Settings, disabled: bool, change: Callback<Edit>) -> Element {
    rsx! {
        div { class: "space-y-3 px-4 py-3",
            for Spec { label, range, get, set, shown } in specs {
                label { key: "{label}", class: "grid grid-cols-[minmax(100px,1fr)_minmax(80px,1.4fr)_68px] items-center gap-3 type-callout text-secondary",
                    span { "{label}" }
                    LevelSlider {
                        min: range.0, max: range.1, step: range.2,
                        value: f64::from(get(lab)),
                        disabled,
                        label,
                        onchange: move |to: f64| change.call(Box::new(move |s: &mut Settings| set(s, to as f32))),
                    }
                    span { class: "text-right tabular-nums", "{shown(get(lab))}" }
                }
            }
        }
    }
}

#[component]
fn Pills(
    options: Vec<&'static str>,
    selected: Option<&'static str>,
    disabled: bool,
    onselect: EventHandler<usize>,
) -> Element {
    rsx! {
        div { class: "flex flex-wrap gap-2 px-4 pt-3",
            for (at, option) in options.into_iter().enumerate() {
                button {
                    key: "{option}",
                    r#type: "button",
                    disabled,
                    "aria-pressed": "{selected == Some(option)}",
                    class: if selected == Some(option) { "rounded-pill px-3 py-1.5 type-callout-emphasized disabled:opacity-50 bg-key-bg text-white" } else { "rounded-pill px-3 py-1.5 type-callout-emphasized disabled:opacity-50 bg-quaternary text-primary" },
                    onclick: move |_| onselect.call(at),
                    "{option}"
                }
            }
        }
    }
}

#[component]
pub fn Lab() -> Element {
    let runtime = use_runtime();
    let mut lab = use_signal({
        let runtime = runtime.clone();
        move || ciel_runtime::player::read_lab(&runtime.online().store())
    });
    let exclusive = use_hook(|| runtime.player().output.get().starts_with("Active"));
    let change = use_callback(move |edit: Edit| {
        let mut next = lab.peek().clone();
        edit(&mut next);
        let next = next.normalized();
        runtime.player().set_lab(next.clone());
        lab.set(next);
    });
    let now = lab.read().clone();
    let disabled = exclusive;
    let (mode, note) = match now.spatial_mode {
        Spatial::Widen => ("Widen", "Wider stereo image with a short cross-feed."),
        Spatial::Crossfeed => (
            "Crossfeed",
            "For headphones: lows bleed to the other ear, like listening to speakers.",
        ),
        Spatial::Speakers => (
            "Speakers",
            "Two virtual speakers through a simple head model.",
        ),
    };
    let room = ROOMS.iter().find(|(_, [size, damping, mix, delay])| {
        (
            now.reverb_room_size,
            now.reverb_damping,
            now.reverb_mix,
            now.reverb_pre_delay,
        ) == (*size, *damping, *mix, *delay)
    });
    let room = room.map(|(name, _)| *name);
    let dynamic = now.equalizer_mode == Equalizer::Dynamic;
    let kind = if dynamic { "Dynamic" } else { "Manual" };
    let width = if now.tone_focused { "Focused" } else { "Broad" };
    rsx! {
        Frame { title: "Audio Lab",
            if disabled {
                p { class: FOOTER, "Audio effects are bypassed during exclusive playback." }
            }
            h2 { class: FIRST_HEADING, "Spatial" }
            section { class: "{GROUP} mb-4",
                Toggle {
                    label: "Wide stage", detail: "Stereo spatial processing.", icon: "Waveform",
                    checked: now.spatial, disabled,
                    onchange: move |on| change.call(Box::new(move |s: &mut Settings| s.spatial = on)),
                }
                if now.spatial {
                    Pills {
                        options: vec!["Widen", "Crossfeed", "Speakers"], selected: mode, disabled,
                        onselect: move |at: usize| change.call(Box::new(move |s: &mut Settings| {
                            s.spatial_mode = [Spatial::Widen, Spatial::Crossfeed, Spatial::Speakers][at];
                        })),
                    }
                    p { class: "px-4 pt-3 type-callout text-secondary", "{note} Stereo processing." }
                    {sliders(spatial_sliders(now.spatial_mode), &now, disabled, change)}
                }
            }
            h2 { class: HEADING, "8D orbit" }
            section { class: "{GROUP} mb-4",
                Toggle {
                    label: "8D movement", detail: "Moves the stereo image from side to side.", icon: "WaterWaves",
                    checked: now.eight_d, disabled,
                    onchange: move |on| change.call(Box::new(move |s: &mut Settings| s.eight_d = on)),
                }
                if now.eight_d {
                    {sliders(orbit_sliders(), &now, disabled, change)}
                }
            }
            h2 { class: HEADING, "Room reverb" }
            section { class: "{GROUP} mb-4",
                Toggle {
                    label: "Room echo", detail: "Adjust the room response.", icon: "Waveform",
                    checked: now.reverb, disabled,
                    onchange: move |on| change.call(Box::new(move |s: &mut Settings| s.reverb = on)),
                }
                if now.reverb {
                    Pills {
                        options: ROOMS.iter().map(|(name, _)| *name).collect::<Vec<_>>(), selected: room, disabled,
                        onselect: move |at: usize| change.call(Box::new(move |s: &mut Settings| {
                            let [size, damping, mix, delay] = ROOMS[at].1;
                            (s.reverb_room_size, s.reverb_damping) = (size, damping);
                            (s.reverb_mix, s.reverb_pre_delay) = (mix, delay);
                        })),
                    }
                    {sliders(room_sliders(), &now, disabled, change)}
                }
            }
            h2 { class: HEADING, "Equalizer" }
            section { class: "{GROUP} mb-4",
                Toggle {
                    label: "Equalizer", detail: "Adjust tone dynamically or edit individual bands.", icon: "SliderHorizontal3",
                    checked: now.equalizer, disabled,
                    onchange: move |on| change.call(Box::new(move |s: &mut Settings| s.equalizer = on)),
                }
                if now.equalizer {
                    Pills {
                        options: vec!["Dynamic", "Manual"], selected: kind, disabled,
                        onselect: move |at: usize| change.call(Box::new(move |s: &mut Settings| {
                            s.equalizer_mode = [Equalizer::Dynamic, Equalizer::Manual][at];
                        })),
                    }
                    if dynamic {
                        ToneBar { lab, disabled, change }
                        p { class: "px-4 pb-3 type-callout text-secondary", "Drag either end to tilt the sound. Bend the middle to adjust midrange." }
                        Pills {
                            options: vec!["Broad", "Focused"], selected: width, disabled,
                            onselect: move |at: usize| change.call(Box::new(move |s: &mut Settings| s.tone_focused = at == 1)),
                        }
                        p { class: "px-4 py-3 type-callout text-secondary",
                            if now.tone_focused { "Focused changes a narrower range." } else { "Broad changes a wider range." }
                        }
                        button {
                            r#type: "button",
                            disabled,
                            class: "mx-4 mb-3 rounded-pill bg-quaternary px-3 py-1.5 type-callout text-secondary disabled:opacity-50",
                            onclick: move |_| change.call(Box::new(|s: &mut Settings| (s.tone_x, s.tone_y) = (0.0, 0.0))),
                            "Reset tone"
                        }
                    } else {
                        EqCurve { lab, disabled, change }
                    }
                    div { class: "border-t border-primary/10 px-4 py-3",
                        label { class: "flex items-center gap-3 type-callout text-secondary",
                            span { "Left" }
                            LevelSlider {
                                min: -1.0, max: 1.0, step: 0.01, value: f64::from(now.balance),
                                disabled, centered: true, label: "Stereo balance", class: "flex-1",
                                onchange: move |n: f64| change.call(Box::new(move |s: &mut Settings| {
                                    s.balance = if n.abs() < 0.04 { 0.0 } else { n as f32 };
                                })),
                            }
                            span { "Right" }
                            span { class: "w-10 text-right tabular-nums", {format!("{:.2}", now.balance)} }
                        }
                    }
                }
            }
            button {
                r#type: "button",
                class: SECONDARY_BUTTON,
                onclick: move |_| change.call(Box::new(|s: &mut Settings| {
                    // Speed and pitch are set elsewhere, so they stay.
                    *s = Settings { speed: s.speed, pitch: s.pitch, keep_pitch: s.keep_pitch, ..Settings::default() };
                })),
                span { class: "inline-flex items-center gap-2",
                    Icon { name: "ArrowCounterclockwise", size: 15 }
                    "Reset audio effects"
                }
            }
        }
    }
}
