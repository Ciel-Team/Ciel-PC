//! Linking YouTube, then "Make Ciel yours".

use dioxus::prelude::*;

use super::Back;
use crate::i18n::tr;
use crate::{
    account::{Epoch, use_account_changed, use_sign_in},
    look::{Look, Looks},
    pages::settings::{
        accent::{AccentPicker, pill},
        kit::{GROUP, Stored, Toggle},
    },
    state::{Heard, use_runtime},
};

/// One of the crossfade lengths Playback settings offers.
const CROSSFADE: f64 = 6.0;
const THEMES: [(&str, &str); 3] = [("system", "System"), ("light", "Light"), ("dark", "Dark")];

/// "Link your YouTube account"; continues once signed in.
#[component]
pub fn Connect(onback: EventHandler<()>, onnext: EventHandler<()>) -> Element {
    let runtime = use_runtime();
    let Epoch(epoch) = use_context();
    let waiting = use_signal(|| false);
    let changed = use_account_changed();
    let sign_in = use_sign_in(waiting, changed);
    use_effect(move || {
        epoch();
        if runtime.online().cookies().is_some() {
            onnext.call(());
        }
    });
    rsx! {
        section { class: "ciel-welcome-content ciel-artists", "aria-labelledby": "connect-title",
            Back { onback }
            h1 { id: "connect-title", {tr("Link your YouTube account")} }
            p { {tr("Bring over your library, playlists and mixes, and listen along with friends.")} }
            button { class: "ciel-enter", r#type: "button", disabled: waiting(),
                onclick: move |_| sign_in.call(()),
                {tr("Sign in with Google")}
            }
            button { class: "ciel-later", r#type: "button", onclick: move |_| onnext.call(()), {tr("Not now")} }
        }
    }
}

/// Theme, accent, crossfade and AI music.
#[component]
pub fn Taste(onback: EventHandler<()>, onnext: EventHandler<()>) -> Element {
    let runtime = use_runtime();
    let mut looks = use_context::<Looks>().0;
    let fading = use_context::<Heard>().now.read().crossfade > 0.0;
    let look = looks.read().clone();
    let keep = use_callback({
        let runtime = runtime.clone();
        move |to: Look| {
            to.keep(runtime.online());
            looks.set(to);
        }
    });
    rsx! {
        section { class: "ciel-welcome-content ciel-artists", "aria-labelledby": "taste-title",
            Back { onback }
            h1 { id: "taste-title", {tr("Make Ciel yours")} }
            div { class: "ciel-taste-body",
                h2 { class: "type-title-3-emphasized text-primary", {tr("Appearance")} }
                div { role: "radiogroup", "aria-label": tr("Appearance"), class: "mt-3 flex flex-wrap gap-1.5",
                    for (value, label) in THEMES.map(|(value, label)| (value, tr(label))) {
                        button { key: "{value}", r#type: "button", role: "radio",
                            "aria-checked": "{look.theme == value}",
                            class: pill(look.theme == value),
                            onclick: {
                                let look = look.clone();
                                move |_| keep.call(Look { theme: value.to_owned(), ..look.clone() })
                            },
                            "{label}"
                        }
                    }
                }
                AccentPicker { look: look, onchange: keep }
                section { class: GROUP,
                    Toggle {
                        label: tr("Crossfade"),
                        detail: tr("Fades each song into the next"),
                        icon: "Waveform",
                        checked: fading,
                        onchange: move |on| {
                            runtime.player().set_crossfade(if on { CROSSFADE } else { 0.0 });
                        },
                    }
                    Stored {
                        name: "hideAiMusic",
                        label: tr("Hide AI music"),
                        detail: tr("Keep AI-made songs out of your feed"),
                        icon: "Sparkles",
                    }
                }
            }
            div { class: "ciel-taste-footer", {tr("Change these any time in Settings.")} }
            button { class: "ciel-enter", r#type: "button", onclick: move |_| onnext.call(()), {tr("Next")} }
        }
    }
}
