//! The shared look of the settings pages.

use dioxus::prelude::*;
use serde_json::{Value, json};

use crate::i18n::tr;
use crate::{icons::Icon, state::use_runtime, ui::header::PageHeader};

mod switch;

pub use switch::LiquidSwitch;

pub const GROUP: &str = "ciel-settings-group overflow-hidden rounded-[18px] bg-quinary";
pub const HEADING: &str =
    "mx-4 mt-8 mb-2 type-subhead-emphasized uppercase text-secondary tracking-[0.12em] opacity-80";
pub const FIRST_HEADING: &str =
    "mx-4 mt-0 mb-2 type-subhead-emphasized uppercase text-secondary tracking-[0.12em] opacity-80";
pub const FOOTER: &str = "mx-4 mt-2 type-callout text-secondary";
pub const ROW: &str = "relative flex items-center justify-between px-4 py-[14px] type-title-3 hairline-[16px] transition-colors duration-150 hover:bg-white/5";
pub const CONTROL_ROW: &str = "relative flex items-center justify-between px-4 py-[14px] type-title-3 hairline-[16px] transition-colors duration-150 hover:bg-white/5 cursor-pointer gap-4";
pub const ROW_TEXT: &str = "flex min-w-0 flex-1 flex-col gap-0.5";
pub const ROW_ICON: &str = "grid size-6 flex-none place-items-center text-secondary";
pub const ROW_DETAIL: &str = "type-callout text-secondary";
pub const VALUE: &str =
    "inline-flex items-center gap-1.5 text-right type-body-reduced text-secondary";
pub const INTEGRATION: &str = "relative grid items-center gap-x-3 px-4 py-[11px] type-title-3 hairline-[52px] grid-cols-[24px_minmax(0,1fr)_auto]";
const INTEGRATION_PLAIN: &str = "relative grid items-center gap-x-3 px-4 py-[11px] type-title-3 hairline-[52px] grid-cols-[minmax(0,1fr)_auto]";
pub const INTEGRATION_ICON: &str = "grid size-6 place-items-center rounded-[6px] text-white";
pub const INLINE_BUTTON: &str = "ml-2 rounded-[12px] bg-quaternary px-2.5 py-[3px] type-callout-emphasized text-primary disabled:opacity-50";
pub const INPUT: &str = "w-[220px] flex-none rounded-[10px] border-0 bg-quaternary px-3 py-[7px] type-body text-primary shadow-[inset_0_1px_2px_rgb(0_0_0/0.12)] outline-none placeholder:text-tertiary focus-visible:ring-2 focus-visible:ring-key/60";
pub const PRIMARY_BUTTON: &str = "flex-none rounded-pill bg-key-bg px-4 py-1.5 type-body-emphasized text-white disabled:opacity-45";
pub const SECONDARY_BUTTON: &str = "flex-none rounded-pill bg-quaternary px-4 py-1.5 type-body-emphasized text-primary hover:bg-tertiary/30 disabled:opacity-45";

/// The title and its rows as one column, centred in the page.
#[component]
pub fn Frame(
    #[props(into)] title: String,
    #[props(default = true)] back: bool,
    children: Element,
) -> Element {
    rsx! {
        div { class: "mx-auto max-w-[calc(640px+2*var(--body-gutter))]",
            PageHeader { title, back }
            div { class: "mx-(--body-gutter) mt-5 mb-[120px] max-w-[640px]", {children} }
        }
    }
}

/// A whole row that is its switch's label.
#[component]
pub fn Toggle(
    #[props(into)] label: String,
    #[props(default, into)] detail: String,
    #[props(default)] icon: Option<&'static str>,
    checked: bool,
    #[props(default)] disabled: bool,
    onchange: EventHandler<bool>,
) -> Element {
    let dim = if disabled { "opacity-50" } else { "" };
    rsx! {
        label { class: "{CONTROL_ROW} {dim}",
            if let Some(name) = icon {
                span { class: ROW_ICON, "aria-hidden": "true", Icon { name, size: 18 } }
            }
            span { class: ROW_TEXT,
                span { "{label}" }
                if !detail.is_empty() {
                    span { class: ROW_DETAIL, "{detail}" }
                }
            }
            LiquidSwitch { label: label, checked, disabled, onchange }
        }
    }
}

/// A switch saved in the settings file under version 2's name for it.
#[component]
pub fn Stored(
    name: &'static str,
    #[props(into)] label: String,
    #[props(default, into)] detail: String,
    #[props(default)] icon: Option<&'static str>,
    #[props(default)] otherwise: bool,
) -> Element {
    let runtime = use_runtime();
    let mut on = use_signal(|| {
        let store = runtime.online().store();
        store
            .settings
            .get(name)
            .and_then(Value::as_bool)
            .unwrap_or(otherwise)
    });
    rsx! {
        Toggle {
            label,
            detail,
            icon,
            checked: on(),
            onchange: move |to| {
                runtime.online().keep(name, json!(to));
                ciel_core::choices::changed(name, to);
                on.set(to);
            },
        }
    }
}

/// A few choices side by side, one of them on.
#[component]
pub fn Pills(
    #[props(into)] label: String,
    #[props(into)] value: String,
    /// Each choice's saved value and label.
    options: &'static [(&'static str, &'static str)],
    onchange: EventHandler<&'static str>,
) -> Element {
    rsx! {
        div { role: "radiogroup", "aria-label": "{label}", class: "inline-flex flex-none items-center gap-0.5 rounded-pill bg-quaternary p-[3px]",
            for (key, name) in options {
                button {
                    key: "{key}",
                    r#type: "button",
                    role: "radio",
                    "aria-checked": "{value == *key}",
                    class: "rounded-pill px-3 py-1 type-callout-emphasized transition-[background-color,color,box-shadow] duration-150",
                    class: if value == *key { "bg-page text-primary shadow-[0_1px_4px_rgb(0_0_0/0.22)]" } else { "text-secondary hover:text-primary" },
                    onclick: move |_| onchange.call(key),
                    {tr(name)}
                }
            }
        }
    }
}

/// A row that opens a page of its own.
#[component]
pub fn LinkRow(
    #[props(into)] title: String,
    /// The glyph or icon before the name.
    #[props(default)]
    lead: Option<Element>,
    #[props(default, into)] value: String,
    onclick: EventHandler<()>,
) -> Element {
    let grid = match lead {
        Some(_) => INTEGRATION,
        None => INTEGRATION_PLAIN,
    };
    rsx! {
        button {
            r#type: "button",
            class: "ciel-settings-link {grid} w-full cursor-pointer text-start hover:bg-quaternary",
            onclick: move |_| onclick.call(()),
            {lead}
            span { class: "min-w-0", "{title}" }
            span { class: VALUE,
                if !value.is_empty() {
                    span { "{value}" }
                }
                Icon { name: "ChevronRight", size: 16, class: "shrink-0" }
            }
        }
    }
}
