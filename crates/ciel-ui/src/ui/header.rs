//! A page's title and back button.

use dioxus::prelude::*;

use crate::i18n::tr;
use crate::{
    icons::Icon,
    nav::{Route, use_nav},
};

const BACK: &str = "inline-grid size-9 flex-none place-items-center rounded-full transition-[background-color,color] duration-150 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-key";
/// On a page: a quiet grey circle like the other buttons beside artwork.
const PLAIN: &str = "bg-quinary text-primary hover:bg-quaternary";
/// Over artwork: a dark frosted circle that stays visible on any colour.
const OVER: &str = "bg-(--glass-overlay-bg,rgba(38,38,42,0.52)) [color:var(--hero-artist-icon,var(--artist-icon,#ffffff))] [backdrop-filter:blur(22px)_saturate(180%)] shadow-[0_4px_16px_rgba(0,0,0,0.28),inset_0_0_0_1px_var(--glass-overlay-ring,rgba(255,255,255,0.26)),inset_0_1px_0_var(--glass-overlay-highlight,rgba(255,255,255,0.34))] hover:bg-(--glass-overlay-hover,rgba(54,54,60,0.68))";

/// The frosted circle for a button over artwork.
pub const OVERLAY_BUTTON: &str = "inline-grid size-9 flex-none cursor-pointer place-items-center rounded-full bg-(--glass-overlay-bg,rgba(38,38,42,0.52)) [color:var(--hero-artist-icon,var(--artist-icon,#ffffff))] [backdrop-filter:blur(22px)_saturate(180%)] shadow-[0_4px_16px_rgba(0,0,0,0.28),inset_0_0_0_1px_var(--glass-overlay-ring,rgba(255,255,255,0.26)),inset_0_1px_0_var(--glass-overlay-highlight,rgba(255,255,255,0.34))] hover:bg-(--glass-overlay-hover,rgba(54,54,60,0.68))";

/// Steps back through the pages visited, or goes home when there are none.
#[component]
pub fn BackButton(
    #[props(default)] overlay: bool,
    #[props(default, into)] class: String,
) -> Element {
    let nav = use_nav();
    let variant = if overlay { OVER } else { PLAIN };
    rsx! {
        button {
            r#type: "button",
            class: "{BACK} {variant} {class}",
            "aria-label": tr("Back"),
            title: tr("Back"),
            onclick: move |_| {
                if nav.can_back() {
                    nav.back();
                } else {
                    nav.go(Route::Home);
                }
            },
            Icon { name: "ChevronLeft", size: 20 }
        }
    }
}

#[component]
pub fn PageHeader(#[props(into)] title: String, #[props(default)] back: bool) -> Element {
    rsx! {
        div { class: "ciel-page-header mx-(--body-gutter)",
            div { class: "flex items-center gap-3",
                if back {
                    BackButton {}
                }
                h1 { class: "ciel-page-title min-w-0 type-header-emphasized", "{title}" }
            }
        }
    }
}
