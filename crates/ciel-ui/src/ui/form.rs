//! The shared dropdown.

use dioxus::prelude::*;

use crate::{
    icons::Icon,
    ui::popover::{MenuItem, Popover},
};

/// The current choice; clicking opens a menu of the others.
#[component]
pub fn Select(
    label: String,
    value: String,
    options: Vec<(String, String)>,
    onchange: EventHandler<String>,
    #[props(default)] disabled: bool,
) -> Element {
    let mut open = use_signal(|| false);
    let current = options
        .iter()
        .find(|(one, _)| *one == value)
        .map_or("", |(_, shown)| shown);
    rsx! {
        button {
            r#type: "button",
            class: "inline-flex max-w-[240px] min-w-0 flex-none cursor-pointer items-center gap-1.5 rounded-[6px] bg-quaternary py-[3px] ps-2.5 pe-1.5 type-body text-primary transition-[background-color] duration-100 enabled:hover:brightness-125 aria-expanded:brightness-125",
            "aria-haspopup": "menu",
            "aria-label": "{label}: {current}",
            "aria-expanded": "{open}",
            disabled,
            onclick: move |_| open.set(true),
            span { class: "min-w-0 truncate", "{current}" }
            Icon { name: "ChevronUpChevronDown", size: 13, class: "flex-none text-secondary" }
        }
        if open() {
            Popover { place: "below-end", label: label.clone(), onclose: move |()| open.set(false),
                for (one, shown) in options.clone() {
                    MenuItem {
                        key: "{one}",
                        checked: one == value,
                        onselect: move |()| {
                            open.set(false);
                            onchange.call(one.clone());
                        },
                        "{shown}"
                    }
                }
            }
        }
    }
}
