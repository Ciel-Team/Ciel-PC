//! Settings › Discord. Ciel shows the song through the Discord app on this computer, so
//! no account or token is needed.
//!
//! shortcut: the card's name and online status are whatever Discord sets.

use ciel_runtime::discord::{Options, Profile};
use dioxus::prelude::*;

use super::kit::{CONTROL_ROW, FOOTER, Frame, GROUP, INPUT, Toggle};
use crate::{state::use_runtime, ui::form::Select};

const ACTIVITIES: [(&str, &str); 4] = [
    ("listening", "Listening to"),
    ("playing", "Playing"),
    ("watching", "Watching"),
    ("competing", "Competing in"),
];

#[component]
pub fn Discord() -> Element {
    let runtime = use_runtime();
    let mut kept = use_signal({
        let runtime = runtime.clone();
        move || Profile::read(runtime.online())
    });
    let save = use_callback(move |(on, options): (bool, Options)| {
        runtime
            .discord()
            .save(runtime.online(), on, options.clone());
        kept.set((on, options));
    });
    let change = use_callback(move |change: Box<dyn FnOnce(&mut Options)>| {
        let (on, mut options) = kept();
        change(&mut options);
        save.call((on, options));
    });
    let (on, options) = kept();
    let activities: Vec<(String, String)> = ACTIVITIES
        .iter()
        .map(|(value, name)| ((*value).to_owned(), (*name).to_owned()))
        .collect();
    rsx! {
        Frame { title: "Discord",
            section { class: GROUP,
                Toggle {
                    label: "Show what you’re playing",
                    checked: on,
                    onchange: move |on| {
                        let options = kept().1;
                        save.call((on, options));
                    },
                }
                if on {
                    label { class: CONTROL_ROW,
                        span { "Activity" }
                        Select {
                            label: "Activity",
                            value: options.activity_type.clone(),
                            options: activities,
                            onchange: move |value| change.call(Box::new(move |o: &mut Options| o.activity_type = value)),
                        }
                    }
                    Toggle {
                        label: "Lead with the song",
                        detail: "Member lists show the song title instead of the artist.",
                        checked: options.use_details,
                        onchange: move |v| change.call(Box::new(move |o: &mut Options| o.use_details = v)),
                    }
                    Toggle {
                        label: "Listen button",
                        checked: options.button1_visible,
                        onchange: move |v| change.call(Box::new(move |o: &mut Options| o.button1_visible = v)),
                    }
                    if options.button1_visible {
                        Words {
                            label: "Listen button text",
                            hint: "Listen on Ciel",
                            value: options.button1_text.clone(),
                            onchange: move |text| change.call(Box::new(move |o: &mut Options| o.button1_text = text)),
                        }
                    }
                    Toggle {
                        label: "Ciel button",
                        checked: options.button2_visible,
                        onchange: move |v| change.call(Box::new(move |o: &mut Options| o.button2_visible = v)),
                    }
                    if options.button2_visible {
                        Words {
                            label: "Ciel button text",
                            hint: "Visit Ciel",
                            value: options.button2_text,
                            onchange: move |text| change.call(Box::new(move |o: &mut Options| o.button2_text = text)),
                        }
                    }
                }
            }
            p { class: FOOTER,
                "Needs Discord open here. Buttons can use {{song_name}}, {{artist_name}}, {{album_name}}."
            }
        }
    }
}

/// The text on a button.
#[component]
fn Words(
    label: &'static str,
    hint: &'static str,
    value: String,
    onchange: EventHandler<String>,
) -> Element {
    rsx! {
        label { class: CONTROL_ROW,
            span { "{label}" }
            input {
                class: INPUT,
                placeholder: hint,
                value: "{value}",
                onkeydown: crate::keys::stay,
                onchange: move |event| onchange.call(event.value()),
            }
        }
    }
}
