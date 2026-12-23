//! The Audio Lab tone line: two opposing shelves and a mid-range bell, dragged together.

use std::{f64::consts::PI, rc::Rc};

use ciel_audio::lab::Settings;
use dioxus::prelude::*;

use super::curves::{Edit, Rect, keyed, rect_of};
use crate::i18n::{fill, tr};

const TONE_HEIGHT: f64 = 150.0;
const INSET: f64 = 16.0;

#[derive(Clone, Copy, PartialEq)]
enum Handle {
    Low,
    Mid,
    High,
}

impl Handle {
    const ALL: [Self; 3] = [Self::Low, Self::Mid, Self::High];

    fn at(fraction: f64) -> Self {
        match fraction {
            f if f < 0.25 => Self::Low,
            f if f > 0.75 => Self::High,
            _ => Self::Mid,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Low => tr("Bass tilt"),
            Self::Mid => tr("Midrange contour"),
            Self::High => tr("Treble tilt"),
        }
    }

    fn value(self, x: f64, y: f64) -> f64 {
        match self {
            Self::Low => -x,
            Self::Mid => y,
            Self::High => x,
        }
    }

    /// The tilt and contour after this handle is put at `gain`.
    fn moved(self, gain: f64, x: f64, y: f64) -> (f64, f64) {
        let value = gain.round().clamp(-5.0, 5.0);
        match self {
            Self::Low => (-value, y),
            Self::Mid => (x, value),
            Self::High => (value, y),
        }
    }
}

/// How high the tone line stands at `t` along it, -1 to 1.
fn tone_shape(t: f64, x: f64, y: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    (x / 5.0 * (2.0 * t - 1.0) + y / 5.0 * (PI * t).sin()).clamp(-1.0, 1.0)
}

/// Two opposing shelves and a mid-range bell, dragged as one line.
#[component]
pub fn ToneBar(lab: ReadSignal<Settings>, disabled: bool, change: Callback<Edit>) -> Element {
    let mut selected = use_signal(|| None::<Handle>);
    let mut drawing = use_signal(|| None::<Rc<MountedData>>);
    let mut drag = use_signal(|| None::<(Handle, Rect)>);
    let mut width = use_signal(|| 608.0f64);
    let (x, y) = (f64::from(lab.read().tone_x), f64::from(lab.read().tone_y));
    let set = use_callback(move |(handle, gain): (Handle, f64)| {
        let now = (f64::from(lab.peek().tone_x), f64::from(lab.peek().tone_y));
        let next = handle.moved(gain, now.0, now.1);
        if next != now {
            change.call(Box::new(move |s: &mut Settings| {
                (s.tone_x, s.tone_y) = (next.0 as f32, next.1 as f32);
            }));
        }
    });
    let wide = width();
    let usable = (wide - 2.0 * INSET).max(1.0);
    let height = TONE_HEIGHT - 2.0 * INSET;
    let point = move |t: f64| {
        let up = (1.0 - tone_shape(t, x, y)) / 2.0;
        (INSET + usable * t, INSET + height * up)
    };
    let path: String = (0..=100)
        .map(|i| {
            let (px, py) = point(f64::from(i) / 100.0);
            let pen = if i == 0 { "M" } else { "L" };
            format!("{pen}{px} {py}")
        })
        .collect::<Vec<_>>()
        .join(" ");
    let gain_at = move |rect: Rect, client_y: f64| {
        let down = ((client_y - rect.1) / rect.3 * TONE_HEIGHT - INSET) / height;
        ((1.0 - 2.0 * down.clamp(0.0, 1.0)) * 5.0).round()
    };
    let signed = |n: f64| {
        let sign = if n > 0.0 { "+" } else { "" };
        format!("{sign}{n}")
    };
    rsx! {
        div { class: "px-4",
            // Measured through this box, because Dioxus can only measure HTML elements.
            div {
                onmounted: move |event| drawing.set(Some(event.data())),
                onresize: move |event| {
                    if let Ok(size) = event.get_content_box_size()
                        && size.width > 32.0
                    {
                        width.set(size.width);
                    }
                },
            svg {
                view_box: "0 0 {wide} 150",
                class: "block h-[150px] w-full touch-none select-none",
                "aria-label": tr("Dynamic tone control"),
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
                    let t = ((at.x - rect.0) / rect.2 * wide - INSET) / usable;
                    let handle = Handle::at(t);
                    selected.set(Some(handle));
                    drag.set(Some((handle, rect)));
                    set.call((handle, gain_at(rect, at.y)));
                },
                onpointermove: move |event| {
                    if let Some((handle, rect)) = *drag.peek() {
                        set.call((handle, gain_at(rect, event.client_coordinates().y)));
                    }
                },
                onpointerup: move |_| drag.set(None),
                onpointercancel: move |_| drag.set(None),
                defs {
                    linearGradient { id: "tone-line", x1: "0", x2: "1", y1: "0", y2: "0",
                        stop { offset: "0%", stop_color: "var(--keyColor)", stop_opacity: ".65" }
                        stop { offset: "50%", stop_color: "var(--keyColor)" }
                        stop { offset: "100%", stop_color: "var(--keyColor)", stop_opacity: ".8" }
                    }
                }
                for t in [0.0, 0.5, 1.0] {
                    line {
                        key: "{t}",
                        x1: "{INSET + usable * t}", x2: "{INSET + usable * t}",
                        y1: "{INSET}", y2: "{TONE_HEIGHT - INSET}",
                        stroke: "currentColor", stroke_opacity: ".12",
                    }
                }
                line { x1: "{INSET}", x2: "{wide - INSET}", y1: "{TONE_HEIGHT / 2.0}", y2: "{TONE_HEIGHT / 2.0}", stroke: "currentColor", stroke_opacity: ".23" }
                path { d: "{path}", fill: "none", stroke: "var(--keyColor)", stroke_opacity: ".16", stroke_width: "12", stroke_linecap: "round" }
                path { d: "{path}", fill: "none", stroke: "url(#tone-line)", stroke_width: "5", stroke_linecap: "round" }
                for (i, handle) in Handle::ALL.into_iter().enumerate() {
                    g {
                        key: "{handle.name()}",
                        role: "slider",
                        tabindex: if disabled { "-1" } else { "0" },
                        "aria-label": handle.name(),
                        "aria-valuemin": "-5",
                        "aria-valuemax": "5",
                        "aria-valuenow": "{handle.value(x, y)}",
                        "aria-disabled": "{disabled}",
                        class: "group outline-none",
                        onfocus: move |_| selected.set(Some(handle)),
                        onkeydown: move |event| {
                            let now = (f64::from(lab.peek().tone_x), f64::from(lab.peek().tone_y));
                            crate::keys::stay(event.clone());
                            let value = handle.value(now.0, now.1);
                            if let (false, Some(to)) = (disabled, keyed(&event.key(), value, 1.0, 5.0)) {
                                event.prevent_default();
                                selected.set(Some(handle));
                                set.call((handle, to));
                            }
                        },
                        circle { cx: "{point(i as f64 / 2.0).0}", cy: "{point(i as f64 / 2.0).1}", r: "14", fill: "transparent" }
                        circle { cx: "{point(i as f64 / 2.0).0}", cy: "{point(i as f64 / 2.0).1}", r: if selected() == Some(handle) { "11" } else { "8" }, fill: "var(--keyColor)" }
                        circle { cx: "{point(i as f64 / 2.0).0}", cy: "{point(i as f64 / 2.0).1}", r: if selected() == Some(handle) { "8" } else { "5" }, fill: "white" }
                        circle { cx: "{point(i as f64 / 2.0).0}", cy: "{point(i as f64 / 2.0).1}", r: "14", fill: "none", stroke: "var(--keyColor)", class: "opacity-0 group-focus-visible:opacity-100" }
                    }
                }
            }
            }
            p { class: "pb-3 text-center type-callout text-secondary", "aria-live": "polite",
                {fill("Tilt {signed} · Contour {signed}", &[("signed", &signed(x))])}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tone_line_moves_as_the_web_draws_it() {
        assert_eq!(Handle::Low.moved(3.0, 0.0, 1.0), (-3.0, 1.0));
        assert_eq!(tone_shape(1.0, 5.0, 0.0), 1.0);
    }
}
