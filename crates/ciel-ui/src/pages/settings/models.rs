//! An AI model in Settings: what it does, whether it is here, and a button to get or delete
//! it. Each also downloads by itself the first time a feature needs it.

use std::time::Duration;

use ciel_runtime::models::{self, MODELS, State};
use dioxus::prelude::*;

use super::kit::{ROW, ROW_DETAIL, ROW_TEXT, SECONDARY_BUTTON};

#[component]
pub fn ModelRow(at: usize) -> Element {
    let mut state = use_signal(move || models::state(at));
    let mut problem = use_signal(String::new);
    // Downloads run on their own, so the row looks again while it is on screen.
    use_future(move || async move {
        loop {
            tokio::time::sleep(Duration::from_millis(500)).await;
            let now = models::state(at);
            if *state.peek() != now {
                state.set(now);
            }
        }
    });
    let model = &MODELS[at];
    let megabytes = models::bytes(model).div_ceil(1_000_000);
    let line = match state() {
        State::Ready => format!("Ready · {megabytes} MB · {}", model.license),
        State::Missing => format!("Not downloaded · {megabytes} MB · {}", model.license),
        State::Downloading(done) => format!("Downloading… {:.0}%", done * 100.0),
        State::Failed(why) => why,
    };
    let action = match state() {
        State::Ready => "Delete",
        State::Downloading(_) => "Downloading",
        State::Failed(_) => "Try Again",
        State::Missing => "Download",
    };
    rsx! {
        div { class: "{ROW} gap-3",
            span { class: ROW_TEXT,
                span { "{model.title}" }
                span { class: ROW_DETAIL, "{model.purpose}" }
                span { class: ROW_DETAIL, role: "status",
                    if problem().is_empty() {
                        "{line}"
                    } else {
                        "{problem}"
                    }
                }
            }
            button {
                r#type: "button",
                class: SECONDARY_BUTTON,
                "aria-label": "{action} {model.title}",
                disabled: matches!(state(), State::Downloading(_)),
                onclick: move |_| {
                    problem.set(String::new());
                    if *state.peek() == State::Ready {
                        if let Err(failed) = models::remove(at) {
                            problem.set(format!("{failed:#}"));
                        }
                    } else {
                        models::download(at);
                    }
                    state.set(models::state(at));
                },
                "{action}"
            }
        }
    }
}
