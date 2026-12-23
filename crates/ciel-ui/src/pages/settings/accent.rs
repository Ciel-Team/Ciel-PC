//! Appearance › Accent: Ciel grey, a preset colour or a colour code, as a solid,
//! gradient, mesh or custom colours.

use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::{
    icons::Icon,
    look::{ACCENT_STYLES, DEFAULT_MULTI, Look, SWATCHES, color_code},
};

const SWATCH: &str = "grid size-8 place-items-center rounded-full border border-black/15 outline-none focus-visible:ring-2 focus-visible:ring-key";
const ROUND: &str =
    "grid size-8 place-items-center rounded-full bg-quaternary text-primary hover:bg-quinary";

pub fn pill(on: bool) -> String {
    let tone = if on {
        "bg-key-bg text-white"
    } else {
        "bg-quaternary text-primary hover:bg-quinary"
    };
    format!(
        "rounded-pill px-3 py-1.5 type-callout-emphasized outline-none focus-visible:ring-2 focus-visible:ring-key {tone}"
    )
}

#[component]
pub fn AccentPicker(look: Look, onchange: EventHandler<Look>) -> Element {
    let mut slot = use_signal(|| 0usize);
    let mut code = use_signal(|| None::<String>);
    let editing = look.accent_style == "multi";
    let current = slot().min(look.multi.len().saturating_sub(1));
    let shown = match look.multi.get(current) {
        Some(colour) if editing => colour.clone(),
        _ => look.accent.clone(),
    };
    let choose = use_callback({
        let look = look.clone();
        move |colour: String| {
            let mut to = look.clone();
            match to.multi.get_mut(current) {
                Some(slot) if editing => *slot = colour,
                _ => to.accent = colour,
            }
            onchange.call(to);
        }
    });
    let typed = use_callback(move |()| {
        let entered = code.peek().clone();
        code.set(None);
        if let Some(colour) = entered.as_deref().and_then(color_code) {
            choose.call(colour);
        }
    });
    let wrong = code
        .read()
        .as_deref()
        .is_some_and(|text| !text.is_empty() && color_code(text).is_none());
    let written = code.read().clone().unwrap_or_else(|| match shown.as_str() {
        "neutral" => String::new(),
        colour => colour.to_uppercase(),
    });
    rsx! {
        h2 { class: "mt-5 type-title-3-emphasized text-primary", {tr("Accent")} }
        p { class: "mt-1 type-callout text-secondary",
            {tr("Pick a colour and how it fills buttons, switches and highlights.")}
        }
        div { role: "radiogroup", "aria-label": tr("Accent fill"), class: "mt-3 flex flex-wrap gap-1.5",
            for (id, label) in ACCENT_STYLES.map(|(id, label)| (id, tr(label))) {
                button {
                    key: "{id}",
                    r#type: "button",
                    role: "radio",
                    "aria-checked": "{look.accent_style == id}",
                    class: pill(look.accent_style == id),
                    onclick: {
                        let look = look.clone();
                        move |_| onchange.call(Look { accent_style: id.to_owned(), ..look.clone() })
                    },
                    "{label}"
                }
            }
        }
        if editing {
            p { class: "mt-4 type-callout text-secondary",
                {tr("Your colours, left to right. Pick one, then choose its colour below.")}
            }
            div { class: "mt-2 flex flex-wrap items-center gap-2",
                for (at, colour) in look.multi.clone().into_iter().enumerate() {
                    button {
                        key: "{at}",
                        r#type: "button",
                        "aria-label": fill("Colour {at_1}, {colour}", &[("at_1", &(at + 1)), ("colour", &colour)]),
                        "aria-pressed": "{at == current}",
                        class: "size-8 rounded-full border border-black/15 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-key",
                        class: if at == current { "outline-2 outline-offset-2 outline-primary" } else { "outline-none" },
                        style: "background-color: {colour}",
                        onclick: move |_| slot.set(at),
                    }
                }
                if look.multi.len() < DEFAULT_MULTI.len() {
                    button {
                        r#type: "button",
                        "aria-label": tr("Add a colour"),
                        class: ROUND,
                        onclick: {
                            let (look, shown) = (look.clone(), shown.clone());
                            move |_| {
                                let mut to = look.clone();
                                slot.set(to.multi.len());
                                // A multi-colour accent holds only real colours.
                                to.multi.push(color_code(&shown).unwrap_or_else(|| SWATCHES[0].to_owned()));
                                onchange.call(to);
                            }
                        },
                        Icon { name: "Plus", size: 14 }
                    }
                }
                if look.multi.len() > 2 {
                    button {
                        r#type: "button",
                        "aria-label": tr("Remove this colour"),
                        class: ROUND,
                        onclick: {
                            let look = look.clone();
                            move |_| {
                                let mut to = look.clone();
                                to.multi.remove(current);
                                slot.set(current.saturating_sub(1));
                                onchange.call(to);
                            }
                        },
                        Icon { name: "Trash", size: 14 }
                    }
                }
            }
        }
        div { class: "mt-4 flex flex-wrap gap-2.5",
            if !editing {
                button {
                    r#type: "button",
                    "aria-pressed": "{look.accent == \"neutral\"}",
                    class: pill(look.accent == "neutral"),
                    onclick: {
                        let look = look;
                        move |_| onchange.call(Look { accent: "neutral".into(), ..look.clone() })
                    },
                    "Ciel"
                }
            }
            for colour in SWATCHES {
                button {
                    key: "{colour}",
                    r#type: "button",
                    "aria-label": "{colour}",
                    "aria-pressed": "{shown == colour}",
                    class: SWATCH,
                    style: "background-color: {colour}",
                    onclick: move |_| choose.call(colour.to_owned()),
                    if shown == colour {
                        Icon { name: "Checkmark", size: 14, class: "text-white" }
                    }
                }
            }
        }
        label { class: "mt-4 flex items-center justify-between gap-4 type-body text-primary",
            {tr("Colour code")}
            input {
                value: "{written}",
                placeholder: "#2B45D8",
                spellcheck: "false",
                maxlength: "7",
                "aria-invalid": "{wrong}",
                class: "w-32 rounded-lg bg-quaternary px-3 py-1.5 font-mono type-body text-primary outline-none focus-visible:ring-2 focus-visible:ring-key aria-invalid:ring-2 aria-invalid:ring-red",
                oninput: move |event| code.set(Some(event.value())),
                onkeydown: move |event| {
                    if event.key() == Key::Named(NamedKey::Enter) {
                        typed.call(());
                    }
                    crate::keys::stay(event);
                },
                onblur: move |_| typed.call(()),
            }
        }
    }
}
