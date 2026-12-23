//! Sort, Search and More at the end of an album header.

use std::sync::Arc;

use ciel_core::{
    links::{self, Preview},
    model::{ListPage, Track},
};
use ciel_runtime::player::local;
use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::{
    actions,
    icons::Icon,
    state::use_runtime,
    ui::{
        detail::CIRCLE,
        downloading::AlbumRow,
        menu::{Back, Playlists},
        popover::{MenuHeader, MenuItem, MenuSeparator, Popover, QueueItems},
        toast::use_toasts,
    },
};

const ORDERS: [(Order, &str); 4] = [
    (Order::Default, "Default order"),
    (Order::Title, "Alphabetical (A to Z)"),
    (Order::Backwards, "Alphabetical (Z to A)"),
    (Order::Reverse, "Reverse order"),
];

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Order {
    #[default]
    Default,
    Title,
    Backwards,
    Reverse,
}

/// The songs in the order chosen; ties keep the album's.
pub fn sorted(mut tracks: Vec<Track>, order: Order) -> Vec<Track> {
    let title = |t: &Track| t.title.to_lowercase();
    match order {
        Order::Default => {}
        Order::Title => tracks.sort_by_key(title),
        Order::Backwards => tracks.sort_by_key(|t| std::cmp::Reverse(title(t))),
        Order::Reverse => tracks.reverse(),
    }
    tracks
}

/// Those whose title or artist holds the words.
pub fn matching(tracks: &[Track], words: &str) -> Vec<Track> {
    let words = words.trim().to_lowercase();
    let holds = |t: &Track| {
        t.title.to_lowercase().contains(&words) || t.artist_line().to_lowercase().contains(&words)
    };
    tracks.iter().filter(|t| holds(t)).cloned().collect()
}

#[component]
pub fn AlbumActions(
    page: ReadSignal<Arc<ListPage>>,
    tracks: ReadSignal<Vec<Track>>,
    order: Signal<Order>,
    /// The words searched for, while the field is open.
    search: Signal<Option<String>>,
    matches: usize,
) -> Element {
    let mut sorting = use_signal(|| false);
    let mut more = use_signal(|| false);
    let (mut order, mut search) = (order, search);
    let open = search.read().is_some();
    let words = search.read().clone().unwrap_or_default();
    let title = page().title.clone();
    let width = if open {
        "w-[min(240px,calc(100vw-110px))] bg-quinary shadow-[inset_0_0_0_0.75px_var(--systemQuaternary)] [backdrop-filter:blur(16px)] sm:w-[270px]"
    } else {
        "w-[82px] bg-transparent shadow-none"
    };
    let hidden = if open {
        "pointer-events-none scale-75 opacity-0"
    } else {
        "scale-100 opacity-100"
    };
    let total = tracks.read().len();
    rsx! {
        div { class: "relative flex h-9 items-center justify-end overflow-hidden rounded-pill [transition:width_320ms_var(--spring-soft,cubic-bezier(.42,0,.58,1)),background-color_220ms_ease-in-out,box-shadow_220ms_ease-in-out] {width}",
            div { class: "relative",
                button {
                    r#type: "button",
                    tabindex: if open { "-1" } else { "0" },
                    class: "{CIRCLE} shrink-0 transition-[opacity,transform] duration-200 {hidden}",
                    "aria-label": tr("Sort album"),
                    "aria-haspopup": "menu",
                    "aria-expanded": "{sorting}",
                    title: tr("Order"),
                    onclick: move |_| sorting.toggle(),
                    Icon { name: "Line3HorizontalDecrease", size: 17 }
                }
                if sorting() {
                    Popover { place: "below-end", label: fill("Order {title}", &[("title", &title)]), onclose: move |()| sorting.set(false),
                        MenuHeader { {tr("Order")} }
                        for (value, label) in ORDERS.map(|(value, label)| (value, tr(label))) {
                            MenuItem {
                                key: "{label}",
                                checked: order() == value,
                                onselect: move |()| {
                                    order.set(value);
                                    sorting.set(false);
                                },
                                "{label}"
                            }
                        }
                    }
                }
            }
            button {
                r#type: "button",
                tabindex: if open { "-1" } else { "0" },
                class: "{CIRCLE} ml-2.5 shrink-0 transition-[opacity,transform] duration-200 {hidden}",
                "aria-label": tr("Search album"),
                "aria-expanded": "{open}",
                title: tr("Search"),
                onclick: move |_| search.set(Some(String::new())),
                Icon { name: "Magnifyingglass", size: 17 }
            }
            if open {
                div { class: "animate-fade absolute inset-0 flex items-center gap-1.5 rounded-pill pr-1.5 pl-3",
                    Icon { name: "Magnifyingglass", size: 15, class: "shrink-0 text-secondary" }
                    input {
                        r#type: "text",
                        inputmode: "search",
                        value: "{words}",
                        placeholder: tr("Find in album"),
                        "aria-label": tr("Filter songs in album"),
                        autocomplete: "off",
                        spellcheck: "false",
                        class: "m-0 min-w-0 flex-1 appearance-none border-0 bg-transparent p-0 type-body text-primary shadow-none outline-none placeholder:text-tertiary focus:outline-none",
                        onmounted: move |event| async move {
                            let _ = event.set_focus(true).await;
                        },
                        oninput: move |event| search.set(Some(event.value())),
                        onkeydown: move |event| {
                            if event.key() == Key::Named(NamedKey::Escape) {
                                search.set(None);
                            }
                            crate::keys::stay(event);
                        },
                    }
                    if !words.is_empty() {
                        span { class: "shrink-0 type-caption-1 text-secondary tabular-nums", "{matches}/{total}" }
                    }
                    button {
                        r#type: "button",
                        "aria-label": tr("Close album search"),
                        title: tr("Close"),
                        class: "grid size-6 shrink-0 place-items-center rounded-full text-secondary transition-colors hover:bg-quaternary hover:text-primary",
                        onclick: move |_| search.set(None),
                        Icon { name: "Xmark", size: 14 }
                    }
                }
            }
        }
        div { class: "relative",
            button {
                r#type: "button",
                class: CIRCLE,
                "aria-label": fill("More options for {title}", &[("title", &title)]),
                "aria-haspopup": "menu",
                "aria-expanded": "{more}",
                title: tr("More"),
                onclick: move |_| more.toggle(),
                Icon { name: "Ellipsis", size: 18 }
            }
            if more() {
                More { page, tracks, onclose: move |()| more.set(false) }
            }
        }
    }
}

#[component]
fn More(
    page: ReadSignal<Arc<ListPage>>,
    tracks: ReadSignal<Vec<Track>>,
    onclose: EventHandler<()>,
) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let page = page();
    let empty = tracks.read().is_empty();
    let mut choosing = use_signal(|| false);
    let signed = runtime.online().cookies().is_some();
    let ids: Vec<String> = tracks
        .read()
        .iter()
        .map(|track| track.video_id.clone())
        .filter(|id| local::is_youtube(id))
        .collect();
    let add = use_callback({
        let runtime = runtime;
        move |next: bool| {
            runtime.add(tracks.peek().clone(), next);
            toasts.say(if next {
                tr("Playing next")
            } else {
                tr("Added to queue")
            });
            onclose.call(());
        }
    });
    if choosing() {
        return rsx! {
            Popover { place: "below-end", label: page.title.clone(), onclose,
                Back { onback: move |()| choosing.set(false) }
                Playlists { ids, ondone: move |()| onclose.call(()) }
            }
        };
    }
    rsx! {
        Popover { place: "below-end", label: page.title.clone(), onclose,
            if signed && !ids.is_empty() {
                MenuItem {
                    symbol: "TextBadgePlus",
                    trailing: rsx! { Icon { name: "ChevronRight", size: 14 } },
                    onselect: move |()| choosing.set(true),
                    {tr("Add to playlist")}
                }
                MenuSeparator {}
            }
            QueueItems { disabled: empty, onadd: add }
            MenuSeparator {}
            AlbumRow {
                id: page.id.clone(),
                title: page.title.clone(),
                tracks: tracks.read().clone(),
                onclose,
            }
            MenuSeparator {}
            MenuItem {
                symbol: "SquareAndArrowUp",
                onselect: move |()| {
                    let by = page.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ");
                    let about = Preview {
                        title: &page.title,
                        by: &by,
                        art: page.thumbnail.as_deref().unwrap_or_default(),
                        album: "",
                    };
                    if let Some(link) = links::share("album", &page.id, about) {
                        actions::copy_text(&link);
                        toasts.say(tr("Link copied"));
                    }
                    onclose.call(());
                },
                {tr("Share")}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str) -> Track {
        Track {
            title: title.to_owned(),
            ..Track::default()
        }
    }

    #[test]
    fn orders_and_finds_songs() {
        let titles = |tracks: Vec<Track>| tracks.into_iter().map(|t| t.title).collect::<Vec<_>>();
        let album = vec![song("b"), song("A"), song("c")];
        assert_eq!(titles(sorted(album.clone(), Order::Title)), ["A", "b", "c"]);
        assert_eq!(
            titles(sorted(album.clone(), Order::Reverse)),
            ["c", "A", "b"]
        );
        assert_eq!(titles(matching(&album, " a ")), ["A"]);
    }
}
