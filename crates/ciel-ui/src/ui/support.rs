//! Shows the support request on about one launch in twenty.

use dioxus::prelude::*;

use crate::{
    pages::settings::credit::CommunityLinks,
    ui::dialog::{Dialog, DialogButton},
};

#[component]
pub fn SupportPrompt() -> Element {
    // Decided once per launch.
    let mut shown = use_signal(|| fastrand::u8(0..20) == 0);
    if !shown() {
        return rsx! {};
    }
    rsx! {
        Dialog {
            title: "Support Ciel",
            description: "Support Ciel, visit the website, or join the Discord Server.",
            onclose: move |()| shown.set(false),
            actions: rsx! {
                DialogButton { onclick: move |()| shown.set(false), "Close" }
            },
            CommunityLinks { onopen: move |()| shown.set(false) }
        }
    }
}
