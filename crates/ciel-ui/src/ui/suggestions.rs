//! Tappable guesses under a name, description or prompt field.

use dioxus::prelude::*;

use crate::pages::settings::kit::SECONDARY_BUTTON;

#[component]
pub fn Suggestions(options: Vec<String>, onpick: EventHandler<String>) -> Element {
    rsx! {
        if !options.is_empty() {
            div { class: "flex flex-wrap gap-2",
                for option in options {
                    button {
                        key: "{option}",
                        r#type: "button",
                        class: "{SECONDARY_BUTTON} max-w-full text-left",
                        onclick: {
                            let option = option.clone();
                            move |_| onpick.call(option.clone())
                        },
                        "{option}"
                    }
                }
            }
        }
    }
}
