//! Mood and genre tiles, each tinted with its first cover.

use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, PoisonError},
};

use ciel_core::{
    model::{BrowsePage, Category, CategoryGroup},
    pictures::sized,
};
use ciel_runtime::online::Online;
use dioxus::prelude::*;
use tokio::sync::Semaphore;

use crate::i18n::tr;
use crate::{
    nav::{Route, use_nav},
    state::use_runtime,
};

/// Covers already loaded, by page.
static BORROWED: LazyLock<Mutex<HashMap<String, Option<String>>>> = LazyLock::new(Mutex::default);
/// Each cover needs a page from YouTube, so load only a few at once.
static ASKING: Semaphore = Semaphore::const_new(4);

const TILE: &str = "relative isolate flex aspect-video cursor-pointer items-end overflow-hidden rounded-artwork-lg bg-[radial-gradient(120%_90%_at_100%_0%,color-mix(in_srgb,var(--tile-color)_70%,#fff)_0%,transparent_70%),linear-gradient(160deg,var(--tile-color),color-mix(in_srgb,var(--tile-color)_55%,#000))] px-3.5 py-3 text-white [contain:layout_style_paint] transition-[scale] duration-200 ease-panel hover:scale-[1.015]";

/// The first cover on a page, asked for at the size a tile shows it.
fn first_cover(page: &BrowsePage) -> Option<String> {
    let shelved = page.shelves.iter().flat_map(|shelf| &shelf.items);
    let item = shelved.chain(&page.grid).find(|i| i.thumbnail.is_some());
    match item {
        Some(item) if item.wide => item.thumbnail.clone(),
        Some(item) => item.thumbnail.as_deref().map(|a| sized(a, 480)),
        None => {
            let track = page.tracks.iter().find_map(|t| t.thumbnail.as_deref());
            track.map(|a| sized(a, 480))
        }
    }
}

async fn borrow(online: Online, category: Category) -> Option<String> {
    let key = format!("{} {:?}", category.link.browse_id, category.link.params);
    let held = || {
        BORROWED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
            .cloned()
    };
    if let Some(known) = held() {
        return known;
    }
    let _turn = ASKING.acquire().await.ok()?;
    let link = category.link.clone();
    let got = tokio::task::spawn_blocking(move || online.youtube()?.browse(&link)).await;
    let cover = first_cover(&got.ok()?.ok()?.data);
    BORROWED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(key, cover.clone());
    cover
}

#[component]
pub fn CategoryTiles(groups: Vec<CategoryGroup>) -> Element {
    rsx! {
        for group in groups {
            section { key: "{group.title}", class: "pt-3", "aria-label": "{group.title}",
                h2 { class: "mx-(--body-gutter) type-title-2-emphasized",
                    if group.title.is_empty() { {tr("Browse Categories")} } else { "{group.title}" }
                }
                ul { class: "mx-(--body-gutter) mt-3 mb-8 grid grid-cols-4 gap-5 max-lg:grid-cols-3 max-[607px]:grid-cols-2 max-[607px]:gap-2.5",
                    for category in group.categories {
                        Tile { key: "{category.title}-{category.link.browse_id}-{category.link.params:?}", category }
                    }
                }
            }
        }
    }
}

/// The page's first cover, loaded once the card is near the screen.
pub fn use_borrowed(category: &Category) -> (Signal<bool>, Resource<Option<String>>) {
    let runtime = use_runtime();
    let near = use_signal(|| false);
    let category = category.clone();
    let cover = use_resource(move || {
        let (online, category, near) = (runtime.online().clone(), category.clone(), near());
        async move {
            match near {
                true => borrow(online, category).await,
                false => None,
            }
        }
    });
    (near, cover)
}

#[component]
fn Tile(category: Category) -> Element {
    let nav = use_nav();
    let (mut near, cover) = use_borrowed(&category);
    let mut loaded = use_signal(|| false);
    let fade = format!(
        "opacity: {}; transition: opacity 300ms ease",
        u8::from(loaded())
    );
    let route = Route::Browse {
        id: category.link.browse_id.clone(),
        params: category.link.params.clone(),
        title: category.title.clone(),
    };
    rsx! {
        li {
            class: "[content-visibility:auto] [contain-intrinsic-size:auto_160px]",
            onvisible: move |_| if !*near.peek() { near.set(true) },
            a {
                class: TILE,
                tabindex: "0",
                style: "--tile-color: {category.color}",
                onclick: move |_| nav.go(route.clone()),
                if let Some(cover) = cover().flatten() {
                    img {
                        src: "{cover}",
                        alt: "",
                        referrerpolicy: "no-referrer",
                        loading: "lazy",
                        decoding: "async",
                        draggable: "false",
                        onload: move |_| loaded.set(true),
                        class: "absolute inset-0 size-full object-cover grayscale contrast-[1.05]",
                        style: "{fade}; object-position: 50% 25%",
                    }
                    // The phone's two-tone effect: multiply by the highlight colour,
                    // screen by the shadow.
                    span { "aria-hidden": "true", class: "absolute inset-0 mix-blend-multiply",
                        style: "{fade}; background-color: color-mix(in srgb, var(--tile-color) 68%, #fff)" }
                    span { "aria-hidden": "true", class: "absolute inset-0 mix-blend-screen",
                        style: "{fade}; background-color: color-mix(in srgb, var(--tile-color) 32%, #000)" }
                    span { "aria-hidden": "true", class: "absolute inset-x-0 bottom-0 h-3/5 bg-[linear-gradient(to_top,rgba(0,0,0,0.45),transparent)]", style: "{fade}" }
                }
                span { "aria-hidden": "true", class: "absolute inset-y-0 left-0 w-2.5", style: "background: var(--tile-color)" }
                span { class: "relative type-title-2-emphasized [text-shadow:0_1px_8px_#0000004d]", "{category.title}" }
            }
        }
    }
}
