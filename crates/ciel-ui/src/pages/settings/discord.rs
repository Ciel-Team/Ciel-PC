//! Settings › Discord. Ciel shows the song through the Discord app on this computer, so
//! no account or token is needed.
//!
//! shortcut: the card's name and online status are whatever Discord sets.

use ciel_runtime::discord::{Options, Profile};
use dioxus::prelude::*;

use super::kit::{FOOTER, Frame, GROUP, Toggle};
use crate::i18n::tr;
use crate::state::use_runtime;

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
    let (on, options) = kept();
    rsx! {
        Frame { title: tr("Discord"),
            section { class: GROUP,
                Toggle {
                    label: tr("Show what you’re playing"),
                    checked: on,
                    onchange: move |on| {
                        let options = kept().1;
                        save.call((on, options));
                    },
                }
                if on {
                    Toggle {
                        label: tr("Lead with the song"),
                        detail: tr("Member lists show the song title instead of the artist."),
                        checked: options.use_details,
                        onchange: move |use_details| save.call((kept().0, Options { use_details })),
                    }
                }
            }
            p { class: FOOTER, {tr("Needs Discord open here.")} }
        }
    }
}
