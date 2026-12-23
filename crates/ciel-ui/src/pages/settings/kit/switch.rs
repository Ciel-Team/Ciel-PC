//! The switch control.

use std::{
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
    time::Duration,
};

use dioxus::{html::input_data::MouseButton, prelude::*};

/// How far the thumb moves.
const TRAVEL: f64 = 20.0;

/// A pill toggle that turns into a clear glass lens while pressed or dragged.
#[component]
pub fn LiquidSwitch(
    #[props(into)] label: String,
    checked: bool,
    #[props(default)] disabled: bool,
    onchange: EventHandler<bool>,
) -> Element {
    let mut holding = use_signal(|| false);
    let mut pulses = use_signal(|| 0u32);
    let mut settled = use_signal(|| 0u32);
    let glass = holding() || pulses() != settled();
    // Where the pointer went down and the thumb was, and whether it has moved since.
    let mut pressed = use_signal(|| None::<(f64, f64, bool)>);
    let mut dragged = use_signal(|| None::<f64>);
    // A drag ends with a click, which must not flip the switch again.
    let mut swallow = use_signal(|| false);
    let id = use_hook(|| {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        format!("ciel-switch-{}", NEXT.fetch_add(1, Relaxed))
    });
    let pulse = use_callback(move |()| {
        let turn = pulses() + 1;
        pulses.set(turn);
        spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            settled.set(turn);
        });
    });
    let rest = if checked { 1.0 } else { 0.0 };
    let ratio = dragged().unwrap_or(rest);
    let shown = ratio >= 0.5;
    let (width, height) = if glass { (50.0, 34.0) } else { (38.0, 24.0) };
    let left = 2.0 + ratio * TRAVEL - (width - 38.0) / 2.0;
    let top = (28.0 - height) / 2.0;
    let fill = if shown {
        "var(--ciel-switch, var(--systemGreen))"
    } else {
        "var(--systemQuaternary)"
    };
    let shade = if shown { "0.14" } else { "0.18" };
    let on_class = if shown { " ciel-switch-on" } else { "" };
    // The thumb keeps up with a drag, and springs otherwise.
    let moving = match dragged().is_some() {
        true => "0s, 0.22s, 0.22s, 0.22s, 0.18s, 0.2s",
        false => "0.42s, 0.34s, 0.34s, 0.34s, 0.22s, 0.22s",
    };
    let paint = if glass { "transparent" } else { "#ffffff" };
    let lens = if glass {
        "blur(0.6px) saturate(1.35) contrast(1.06)"
    } else {
        "none"
    };
    let shadow = match (glass, shown) {
        (false, _) => "0 2px 6px rgba(0,0,0,0.22), 0 0 1px rgba(0,0,0,0.12)",
        (true, true) => {
            "0 4px 14px rgba(0,0,0,0.22), 0 0 0 0.75px rgba(255,255,255,0.2), inset 0 1px 1px rgba(255,255,255,0.28), inset 0 2px 3px rgba(50,215,75,0.5), inset 0 -2px 3px rgba(50,215,75,0.55), inset -2px 0 3px rgba(50,215,75,0.45)"
        }
        (true, false) => {
            "0 4px 14px rgba(0,0,0,0.26), 0 0 0 0.75px rgba(255,255,255,0.16), inset 0 1px 1px rgba(255,255,255,0.22), inset 0 -1px 2px rgba(0,0,0,0.22)"
        }
    };
    rsx! {
        span {
            class: "relative inline-flex flex-none touch-none select-none items-center [contain:layout_style]",
            style: "width: 62px; height: 28px",
            id: "{id}",
            onpointerdown: move |event| {
                let primary = event.trigger_button() == Some(MouseButton::Primary);
                if disabled || !primary {
                    return;
                }
                holding.set(true);
                swallow.set(false);
                pressed.set(Some((event.client_coordinates().x, rest, false)));
                // Kept while the pointer strays off the switch.
                let pointer = event.pointer_id();
                document::eval(&format!("document.getElementById('{id}')?.setPointerCapture({pointer})"));
            },
            onpointermove: move |event| {
                let Some((from, start, moved)) = pressed() else {
                    return;
                };
                let across = event.client_coordinates().x - from;
                if !moved && across.abs() < 3.0 {
                    return;
                }
                pressed.set(Some((from, start, true)));
                dragged.set(Some((start + across / TRAVEL).clamp(0.0, 1.0)));
            },
            onpointerup: move |_| {
                holding.set(false);
                let moved = pressed.take().is_some_and(|(.., moved)| moved);
                if let Some(ratio) = dragged.take()
                    && moved
                {
                    swallow.set(true);
                    if (ratio >= 0.5) != checked {
                        onchange.call(ratio >= 0.5);
                    }
                    pulse.call(());
                }
            },
            onpointercancel: move |_| {
                holding.set(false);
                pressed.set(None);
                dragged.set(None);
            },
            onclick: move |event| {
                if swallow() {
                    swallow.set(false);
                    event.prevent_default();
                }
            },
            input {
                r#type: "checkbox",
                class: "peer sr-only",
                "aria-label": "{label}",
                checked,
                disabled,
                onkeydown: crate::keys::stay,
                onchange: move |event| {
                    pulse.call(());
                    onchange.call(event.checked());
                },
            }
            span {
                "aria-hidden": "true",
                class: "absolute inset-0 rounded-pill transition-[background-color,box-shadow] duration-250 ease-in-out{on_class}",
                style: "background-color: {fill}; box-shadow: inset 0 1px 2px rgba(0,0,0,{shade})",
            }
            span {
                "aria-hidden": "true",
                class: "pointer-events-none absolute rounded-pill",
                style: "width: {width}px; height: {height}px; top: {top}px; left: 0; transform: translate3d({left}px, 0, 0); background-color: {paint}; backdrop-filter: {lens}; box-shadow: {shadow}; transition-property: transform, width, height, top, background-color, box-shadow; transition-duration: {moving}; transition-timing-function: var(--spring-hero), var(--spring-hero), var(--spring-hero), var(--spring-hero), ease-in-out, ease-in-out",
            }
        }
    }
}
