//! The Audio Lab equalizer curve and its maths, plus what it shares with the tone line.

use std::rc::Rc;

use ciel_audio::lab::{BANDS, PRESETS, Settings};
use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::ui::controls::LevelSlider;

const WIDTH: f64 = 360.0;
const TOP: f64 = 16.0;
const BOTTOM: f64 = 144.0;
const ZERO: f64 = (TOP + BOTTOM) / 2.0;
const HALF: f64 = (BOTTOM - TOP) / 2.0;
const LEFT: f64 = 24.0;

pub type Edit = Box<dyn FnOnce(&mut Settings)>;

fn band_point(at: usize, gain: f64) -> (f64, f64) {
    let step = (WIDTH - 2.0 * LEFT) / (BANDS.len() - 1) as f64;
    let y = ZERO - gain.clamp(-12.0, 12.0) / 12.0 * HALF;
    (LEFT + at as f64 * step, y)
}

/// The band's gain after dragging from `from` (drawing units) to `y`, in half steps.
fn gain_from_drag(gain: f64, from: f64, y: f64) -> f64 {
    let moved = gain + (from - y) / HALF * 12.0;
    ((moved * 2.0).round() / 2.0).clamp(-12.0, 12.0)
}

fn curve_path(gains: &[f64]) -> String {
    let mut path = String::new();
    let mut before = None;
    for (at, &gain) in gains.iter().enumerate() {
        let (x, y) = band_point(at, gain);
        match before {
            None => path = format!("M {x} {y}"),
            Some((px, py)) => {
                let middle = (px + x) / 2.0;
                path += &format!(" C {middle} {py}, {middle} {y}, {x} {y}");
            }
        }
        before = Some((x, y));
    }
    path
}

pub(super) fn label(hz: f32) -> String {
    match hz >= 1000.0 {
        true => format!("{} kHz", hz / 1000.0),
        false => fill("{hz} Hz", &[("hz", &hz)]),
    }
}

fn decibels(db: f64) -> String {
    let sign = if db > 0.0 { "+" } else { "" };
    fill("{sign}{db} dB", &[("sign", &sign), ("db", &db)])
}

/// The new value after an arrow key, Home, End or 0.
pub(super) fn keyed(key: &Key, value: f64, step: f64, reach: f64) -> Option<f64> {
    match key {
        Key::Named(NamedKey::ArrowUp | NamedKey::ArrowRight) => Some(value + step),
        Key::Named(NamedKey::ArrowDown | NamedKey::ArrowLeft) => Some(value - step),
        Key::Named(NamedKey::Home) => Some(-reach),
        Key::Named(NamedKey::End) => Some(reach),
        Key::Character(typed) if typed == "0" => Some(0.0),
        _ => None,
    }
}

/// Where the drawing is on the screen, as left, top, width and height.
pub(super) type Rect = (f64, f64, f64, f64);

pub(super) async fn rect_of(drawing: Option<Rc<MountedData>>) -> Option<Rect> {
    let rect = drawing?.get_client_rect().await.ok()?;
    let rect = (
        rect.origin.x,
        rect.origin.y,
        rect.size.width,
        rect.size.height,
    );
    (rect.2 > 0.0 && rect.3 > 0.0).then_some(rect)
}

/// A draggable curve over the five bands.
#[component]
pub fn EqCurve(lab: ReadSignal<Settings>, disabled: bool, change: Callback<Edit>) -> Element {
    // The band last touched, which the fine tune slider moves.
    let selected = use_signal(|| 0usize);
    let set = use_callback(move |(at, gain): (usize, f64)| {
        change.call(Box::new(move |s: &mut Settings| {
            if let Some(band) = s.bands.get_mut(at) {
                *band = gain.clamp(-12.0, 12.0) as f32;
            }
        }));
    });
    rsx! {
        div { class: "px-4 pb-4",
            Presets { lab, disabled, change }
            Graph { lab, disabled, selected, set }
            FineTune { lab, disabled, selected, set, change }
        }
    }
}

#[component]
fn Presets(lab: ReadSignal<Settings>, disabled: bool, change: Callback<Edit>) -> Element {
    let preset = PRESETS
        .iter()
        .find(|(_, gains)| lab.read().bands == gains.to_vec())
        .map_or(tr("Custom"), |(name, _)| tr(name));
    rsx! {
        div { class: "mb-3",
            div { class: "mb-2 flex items-center justify-between",
                span { class: "type-callout-emphasized", {tr("EQ presets")} }
                span { class: "type-callout text-secondary", "aria-live": "polite", "{preset}" }
            }
            div { class: "flex flex-wrap gap-1.5", role: "group", "aria-label": tr("Equalizer presets"),
                for (name, gains) in PRESETS {
                    button {
                        key: "{name}",
                        r#type: "button",
                        disabled,
                        "aria-pressed": "{preset == name}",
                        class: if preset == name { "rounded-pill px-3 py-1.5 type-callout disabled:opacity-50 bg-key-bg text-white" } else { "rounded-pill px-3 py-1.5 type-callout disabled:opacity-50 bg-quaternary text-secondary hover:text-primary" },
                        onclick: move |_| change.call(Box::new(move |s: &mut Settings| s.bands = gains.to_vec())),
                        "{name}"
                    }
                }
            }
        }
    }
}

/// The curve itself, dragged band by band.
#[component]
fn Graph(
    lab: ReadSignal<Settings>,
    disabled: bool,
    selected: Signal<usize>,
    set: Callback<(usize, f64)>,
) -> Element {
    let mut drawing = use_signal(|| None::<Rc<MountedData>>);
    // The band held, its gain and height when taken, and the drawing's place then.
    let mut drag = use_signal(|| None::<(usize, f64, f64, Rect)>);
    let bands: Vec<f64> = lab.read().bands.iter().map(|&b| f64::from(b)).collect();
    let path = curve_path(&bands);
    let first = band_point(0, 0.0).0;
    let last = band_point(BANDS.len() - 1, 0.0).0;
    let filled = format!("{path} L {last} {BOTTOM} L {first} {BOTTOM} Z");
    let held = selected().min(BANDS.len() - 1);
    rsx! {
        div {
            class: "mx-auto max-w-[520px]",
            onmounted: move |event| drawing.set(Some(event.data())),
            svg {
                view_box: "0 0 360 176",
                class: "block w-full touch-none select-none",
                "aria-label": tr("Interactive equalizer curve"),
                "data-capture": "true",
                    onpointerdown: move |event| async move {
                        event.prevent_default();
                        let at = event.client_coordinates();
                        let Some(rect) = rect_of(drawing.peek().clone()).await else {
                            return;
                        };
                        if disabled {
                            return;
                        }
                        let x = (at.x - rect.0) / rect.2 * WIDTH;
                        let y = (at.y - rect.1) / rect.3 * 176.0;
                        if !(TOP..=BOTTOM).contains(&y) {
                            return;
                        }
                        // The band nearest to where it was pressed.
                        let step = (WIDTH - 2.0 * LEFT) / (BANDS.len() - 1) as f64;
                        let band = ((x - LEFT) / step).round().clamp(0.0, (BANDS.len() - 1) as f64) as usize;
                        let now = lab.peek().bands.get(band).copied().map_or(0.0, f64::from);
                        // On a handle it drags from there; elsewhere the band jumps first.
                        let handle = band_point(band, now);
                        let gain = match (handle.0 - x).hypot(handle.1 - y) <= 13.0 {
                            true => now,
                            false => gain_from_drag(0.0, ZERO, y),
                        };
                        set.call((band, gain));
                        selected.set(band);
                        drag.set(Some((band, gain, y, rect)));
                    },
                    onpointermove: move |event| {
                        let Some((band, gain, from, rect)) = *drag.peek() else {
                            return;
                        };
                        let y = (event.client_coordinates().y - rect.1) / rect.3 * 176.0;
                        set.call((band, gain_from_drag(gain, from, y)));
                    },
                    onpointerup: move |_| drag.set(None),
                    onpointercancel: move |_| drag.set(None),
                    defs {
                        linearGradient { id: "eq-curve", x1: "0", x2: "0", y1: "0", y2: "1",
                            stop { offset: "0%", stop_color: "var(--keyColor)", stop_opacity: ".3" }
                            stop { offset: "100%", stop_color: "var(--keyColor)", stop_opacity: ".04" }
                        }
                    }
                Grid {}
                    path { d: "{filled}", fill: "url(#eq-curve)", pointer_events: "none" }
                    path { d: "{path}", fill: "none", stroke: "var(--keyColor)", stroke_width: "3", stroke_linecap: "round", pointer_events: "none" }
                for (at, hz) in BANDS.into_iter().enumerate() {
                    Handle {
                        key: "{hz}",
                        lab,
                        disabled,
                        at,
                        hz,
                        gain: bands.get(at).copied().unwrap_or(0.0),
                        held: held == at,
                        selected,
                        set,
                    }
                }
                    for (at, hz) in BANDS.into_iter().enumerate() {
                        text {
                            key: "{hz}",
                            x: "{band_point(at, 0.0).0}", y: "165", text_anchor: "middle",
                            fill: "currentColor", opacity: if held == at { "1" } else { ".65" },
                            font_size: "10", pointer_events: "none",
                            "{label(hz)}"
                        }
                    }
            }
        }
    }
}

/// Grid lines: one per gain step and one per band.
#[component]
fn Grid() -> Element {
    let first = band_point(0, 0.0).0;
    let last = band_point(BANDS.len() - 1, 0.0).0;
    rsx! {
        for gain in [-12, -6, 0, 6, 12] {
            g { key: "{gain}", pointer_events: "none",
                line {
                    x1: "{first}", x2: "{last}",
                    y1: "{band_point(0, f64::from(gain)).1}", y2: "{band_point(0, f64::from(gain)).1}",
                    stroke: "currentColor",
                    stroke_opacity: if gain == 0 { ".35" } else { ".12" },
                    stroke_dasharray: if gain == 0 { "4 4" } else { "none" },
                }
                text {
                    x: "1", y: "{band_point(0, f64::from(gain)).1 + 3.0}",
                    fill: "currentColor", opacity: ".55", font_size: "8",
                    if gain > 0 { "+{gain}" } else { "{gain}" }
                }
            }
        }
        for (at, hz) in BANDS.into_iter().enumerate() {
            line {
                key: "{hz}",
                x1: "{band_point(at, 0.0).0}", x2: "{band_point(at, 0.0).0}",
                y1: "{TOP}", y2: "{BOTTOM}",
                stroke: "currentColor", stroke_opacity: ".1", pointer_events: "none",
            }
        }
    }
}

/// One band's handle, which the keyboard can move too.
#[component]
fn Handle(
    lab: ReadSignal<Settings>,
    disabled: bool,
    at: usize,
    hz: f32,
    gain: f64,
    held: bool,
    selected: Signal<usize>,
    set: Callback<(usize, f64)>,
) -> Element {
    let (x, y) = band_point(at, gain);
    rsx! {
        g {
            role: "slider",
            tabindex: if disabled { "-1" } else { "0" },
            "aria-label": fill("Equalizer {label}", &[("label", &label(hz))]),
            "aria-valuemin": "-12",
            "aria-valuemax": "12",
            "aria-valuenow": "{gain}",
            "aria-disabled": "{disabled}",
            class: "group cursor-grab outline-none active:cursor-grabbing",
            onfocus: move |_| selected.set(at),
            onkeydown: move |event| {
                let now = lab.peek().bands.get(at).copied().map_or(0.0, f64::from);
                let step = if event.modifiers().shift() { 3.0 } else { 1.0 };
                crate::keys::stay(event.clone());
                if let (false, Some(to)) = (disabled, keyed(&event.key(), now, step, 12.0)) {
                    event.prevent_default();
                    selected.set(at);
                    set.call((at, to));
                }
            },
            circle { cx: "{x}", cy: "{y}", r: "13", fill: "transparent" }
            circle {
                cx: "{x}", cy: "{y}",
                r: if held { "8" } else { "6" },
                fill: "var(--keyColor)", stroke: "white", stroke_width: "2",
            }
            circle {
                cx: "{x}", cy: "{y}",
                r: "12", fill: "none", stroke: "var(--keyColor)", stroke_width: "2",
                class: "opacity-0 group-focus-visible:opacity-100",
            }
        }
    }
}

/// The selected band on a slider, and the way back to flat.
#[component]
fn FineTune(
    lab: ReadSignal<Settings>,
    disabled: bool,
    selected: Signal<usize>,
    set: Callback<(usize, f64)>,
    change: Callback<Edit>,
) -> Element {
    let held = selected().min(BANDS.len() - 1);
    let fine = lab.read().bands.get(held).copied().map_or(0.0, f64::from);
    rsx! {
        p { class: "text-center type-callout text-secondary", {tr("Drag the curve up or down to adjust each frequency.")} }
        label { class: "mt-4 flex items-center gap-3 text-secondary",
            span { class: "w-16 type-callout", {tr("Fine tune")} }
            LevelSlider {
                min: -12.0, max: 12.0, step: 0.5, value: fine, disabled, centered: true,
                label: fill("Fine tune {band}", &[("band", &label(BANDS[held]))]),
                class: "flex-1",
                onchange: move |to| set.call((held, to)),
            }
            span { class: "w-14 text-right type-callout tabular-nums", "{decibels(fine)}" }
        }
        p { class: "mt-1 text-right type-caption text-secondary", "{label(BANDS[held])}" }
        button {
            r#type: "button",
            disabled,
            class: "mt-3 w-full rounded-pill bg-quaternary py-1.5 type-callout text-secondary hover:text-primary disabled:opacity-50",
            onclick: move |_| change.call(Box::new(|s: &mut Settings| s.bands = vec![0.0; BANDS.len()])),
            {tr("Reset EQ to flat")}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curves_move_as_the_web_draws_them() {
        assert_eq!(band_point(0, 0.0), (24.0, 80.0));
        assert_eq!(band_point(4, 12.0), (336.0, 16.0));
        assert_eq!(gain_from_drag(0.0, 80.0, 48.0), 6.0);
        assert_eq!(gain_from_drag(10.0, 80.0, 16.0), 12.0);
    }
}
