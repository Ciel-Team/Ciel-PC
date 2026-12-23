//! Suggestions under the search box: completions first, then results.

use std::rc::Rc;

use ciel_core::model::{Completion, Item, Kind, Suggestions};
use dioxus::prelude::*;

use super::field::{Choice, kind_label};
use crate::i18n::fill;
use crate::{
    icons::Icon,
    ui::{art::Art, menu::use_menu},
};

const LIST: &str = "ciel-glass-dropdown absolute top-[calc(100%+3px)] left-0 z-(--z-contextual-menus) max-h-[min(700px,70vh)] w-[min(302px,calc(100vw-24px))] overflow-y-auto rounded-[9px] border border-[#00000033] bg-thick-material py-1.5 shadow-[inset_0_0_0_1px_#ffffff33,0_8px_40px_#0000008c] [backdrop-filter:blur(60px)_saturate(2.2)]";
const QUERY: &str =
    "group/option mx-1.5 cursor-default rounded-[3px] data-active:bg-key-bg data-active:text-white";
const HINT: &str = "grid grid-cols-[16px_minmax(0,1fr)] items-center p-1 type-body text-secondary group-data-active/option:text-white";
const LOCKUP: &str = "group/option mx-1.5 mt-1.5 grid cursor-default grid-cols-[46px_minmax(0,1fr)] items-center gap-x-2.5 rounded-[3px] p-1.5 data-active:bg-key-bg data-active:text-white";

/// Artists are round; everything else is a soft square.
fn rounding(kind: Kind) -> &'static str {
    match kind {
        Kind::Artist => "50%",
        _ => "var(--radius-artwork-small)",
    }
}

#[component]
pub(super) fn List(
    found: Rc<Suggestions>,
    /// The row the arrows or the pointer are on.
    active: Signal<Option<usize>>,
    pick: Callback<Option<Choice>>,
) -> Element {
    let queries = found.queries.len();
    rsx! {
        ul { class: LIST, role: "listbox",
            for (place, completion) in found.queries.iter().cloned().enumerate() {
                Words { key: "q-{completion.text}", place, completion, active, pick }
            }
            for (place, item) in found.items.iter().cloned().enumerate().map(|(n, item)| (n + queries, item)) {
                Found { key: "i-{item.id}", place, item, active, pick }
            }
        }
    }
}

/// One way to finish what is being typed.
#[component]
fn Words(
    place: usize,
    completion: Completion,
    active: Signal<Option<usize>>,
    pick: Callback<Option<Choice>>,
) -> Element {
    let words = completion.text.clone();
    rsx! {
        li {
            class: QUERY,
            "data-active": (active() == Some(place)).then_some("true"),
            onmouseenter: move |_| active.set(Some(place)),
            div {
                role: "option",
                class: HINT,
                onmousedown: move |event| event.prevent_default(),
                onclick: move |_| pick.call(Some(Choice::Words(words.clone()))),
                Icon { name: "Magnifyingglass", size: 13 }
                span { class: "truncate",
                    span { class: "text-primary group-data-active/option:text-white", "{completion.typed}" }
                    span { "{completion.rest}" }
                }
            }
        }
    }
}

/// One result, with its menu when it is a song.
#[component]
fn Found(
    place: usize,
    item: Item,
    active: Signal<Option<usize>>,
    pick: Callback<Option<Choice>>,
) -> Element {
    let menu = use_menu();
    let picked = item.clone();
    rsx! {
        li {
            class: if item.track().is_some() { "{LOCKUP} grid-cols-[46px_minmax(0,1fr)_auto]" } else { "{LOCKUP}" },
            "data-active": (active() == Some(place)).then_some("true"),
            onmouseenter: move |_| active.set(Some(place)),
            onmousedown: move |event| event.prevent_default(),
            onclick: move |_| pick.call(Some(Choice::Result(Box::new(picked.clone())))),
            div { class: "w-[46px]",
                Art {
                    src: item.thumbnail.clone(),
                    width: 46,
                    radius: rounding(item.kind),
                }
            }
            div { class: "flex min-w-0 flex-col",
                span { class: "truncate type-body", "{item.title}" }
                span { class: "mt-px truncate type-callout text-secondary group-data-active/option:text-white",
                    if item.subtitle.is_empty() { "{kind_label(item.kind)}" } else { "{item.subtitle}" }
                }
            }
            if let Some(track) = item.track() {
                button {
                    r#type: "button",
                    class: "ciel-search-suggestion-menu grid size-7 place-items-center rounded-full text-secondary opacity-0 transition-opacity duration-100 ease-in-out group-hover/option:opacity-100 group-data-active/option:text-white focus-visible:opacity-100 hover:bg-quinary group-data-active/option:hover:bg-white/20",
                    "aria-label": fill("More options for {title}", &[("title", &track.title)]),
                    "aria-haspopup": "menu",
                    onclick: move |event| menu.show(track.clone(), &event),
                    Icon { name: "Ellipsis", size: 16 }
                }
            }
        }
    }
}
