//! Who made Ciel, and the community links.

use dioxus::prelude::*;

use crate::i18n::tr;
use crate::update::{CODE, CURRENT};

const PLAIN: &str =
    "cursor-pointer rounded-sm underline-offset-2 hover:underline focus-visible:underline";
const COMMUNITY: [(&str, &str); 3] = [
    ("Donate", "https://ko-fi.com/diimhaze"),
    ("Discord Server", "https://discord.gg/SErc8vKExE"),
    ("Website", "https://ciel.party"),
];

/// A link that opens in the browser. It has no `href`, which the window would follow
/// itself.
#[component]
fn Out(
    to: &'static str,
    #[props(default = PLAIN)] class: &'static str,
    #[props(default)] onopen: Option<EventHandler<()>>,
    children: Element,
) -> Element {
    let open = move || {
        if let Some(then) = onopen {
            then.call(());
        }
        if let Err(problem) = ciel_platform::open::link(to) {
            eprintln!("link: {problem:#}");
        }
    };
    rsx! {
        a {
            class,
            role: "link",
            tabindex: "0",
            onclick: move |_| open(),
            onkeydown: move |event| {
                if event.key() == Key::Named(NamedKey::Enter) {
                    open();
                }
            },
            {children}
        }
    }
}

/// "Ciel made by haze & 0synix", each a link.
#[component]
fn Makers() -> Element {
    rsx! {
        Out { to: "https://github.com/diimhaze/Ciel-Desktop", "Ciel" }
        {tr(" made by ")}
        Out { to: "https://github.com/diimhaze", "haze" }
        " & "
        Out { to: "https://github.com/0xsynix", "0synix" }
    }
}

#[component]
pub fn Credit() -> Element {
    rsx! {
        footer { class: "mt-6 mb-2 text-center type-caption-1 text-secondary",
            Makers {}
            " · {CURRENT} ({CODE}) · "
            Out { to: "https://github.com/diimhaze/Ciel-Desktop/blob/main/LICENSE", "GPLv3" }
            CommunityLinks {}
        }
    }
}

#[component]
pub fn CommunityLinks(#[props(default)] onopen: Option<EventHandler<()>>) -> Element {
    rsx! {
        nav { "aria-label": tr("Ciel community links"), class: "mt-3 flex flex-wrap justify-center gap-2",
            for (label, to) in COMMUNITY.map(|(label, to)| (tr(label), to)) {
                Out {
                    key: "{label}",
                    to,
                    class: "cursor-pointer rounded-pill bg-quinary px-3.5 py-1.5 type-callout-emphasized text-primary hover:bg-quaternary",
                    onopen,
                    "{label}"
                }
            }
        }
    }
}
