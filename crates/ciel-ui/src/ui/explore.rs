//! Explore's row of moods and genres.

use ciel_core::model::{Category, CategoryGroup};
use dioxus::prelude::*;

use crate::i18n::tr;
use crate::{
    nav::{Route, use_nav},
    ui::{
        shelf::{SECTION, Scroller, ShelfTitle},
        tiles::use_borrowed,
    },
};

/// Each destination once, in the service's order.
fn unique(groups: Vec<CategoryGroup>) -> Vec<Category> {
    let mut seen: Vec<Category> = Vec::new();
    for category in groups.into_iter().flat_map(|group| group.categories) {
        if !seen.iter().any(|one| one.link == category.link) {
            seen.push(category);
        }
    }
    seen
}

/// The stripe's colour, a touch darker than YouTube's.
fn stripe(color: &str) -> String {
    let parts: Vec<u8> = color
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse().ok())
        .take(3)
        .collect();
    let base = <[u8; 3]>::try_from(parts).unwrap_or([68; 3]);
    let [r, g, b] = base.map(|v| (f64::from(v) * 0.92).round());
    format!("rgb({r},{g},{b})")
}

#[component]
pub fn MoodRow(groups: Vec<CategoryGroup>) -> Element {
    let categories = unique(groups);
    if categories.is_empty() {
        return rsx! {};
    }
    rsx! {
        section { class: SECTION, "aria-label": tr("Moods and genres"),
            ShelfTitle { title: tr("Moods and genres"), to: None }
            Scroller { kind: "square", class: "[--xs-width:180px] lg:auto-cols-[180px]!",
                for category in categories {
                    Card { key: "{category.title}-{category.link.params:?}", category }
                }
            }
        }
    }
}

#[component]
fn Card(category: Category) -> Element {
    let nav = use_nav();
    let (mut near, cover) = use_borrowed(&category);
    let colour = stripe(&category.color);
    let route = Route::Browse {
        id: category.link.browse_id.clone(),
        params: category.link.params.clone(),
        title: category.title.clone(),
    };
    rsx! {
        li {
            class: "w-[180px] flex-none snap-start",
            onvisible: move |_| if !*near.peek() { near.set(true) },
            a {
                class: "relative isolate block aspect-[181/105] cursor-pointer overflow-hidden rounded-[15px] text-white transition-transform duration-200 hover:scale-[1.015] focus-visible:outline-2 focus-visible:outline-white",
                tabindex: "0",
                style: "background: {colour}",
                onclick: move |_| nav.go(route.clone()),
                if let Some(cover) = cover().flatten() {
                    img {
                        src: "{cover}",
                        alt: "",
                        loading: "lazy",
                        decoding: "async",
                        referrerpolicy: "no-referrer",
                        class: "absolute inset-y-0 right-0 h-full w-[72%] object-cover grayscale mix-blend-multiply",
                        style: "object-position: 50% 0%",
                    }
                    span { class: "absolute inset-0", style: "background: {colour}; opacity: .25" }
                }
                span { class: "absolute inset-0 bg-[linear-gradient(to_bottom,transparent_45%,rgba(0,0,0,.28))]" }
                span { class: "absolute bottom-3 left-3 line-clamp-2 text-[15px] leading-5 font-semibold", "{category.title}" }
            }
        }
    }
}
