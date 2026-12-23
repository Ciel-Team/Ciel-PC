//! The search box and its suggestions: arrows move, Enter picks, Escape closes.

use std::{rc::Rc, time::Duration};

use ciel_core::model::{Item, Kind, Suggestions};
use dioxus::prelude::*;

use super::suggestions::List;
use crate::i18n::tr;
use crate::{
    actions,
    icons::Icon,
    keys::{self, SearchBox},
    nav::use_nav,
    state::{SearchText, use_runtime},
};

const INPUT: &str = "ciel-glass-search h-[38px] w-full rounded-pill border border-search-border pt-1.5 pr-[30px] pb-[5px] pl-7 type-body text-primary placeholder:text-tertiary [&::-webkit-search-cancel-button]:hidden";

/// The text for a result's type.
pub fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Song => tr("Song"),
        Kind::Video => tr("Video"),
        Kind::Album => tr("Album"),
        Kind::Playlist => tr("Playlist"),
        Kind::Artist => tr("Artist"),
        Kind::Episode => tr("Episode"),
        Kind::Podcast => tr("Podcast"),
        _ => "",
    }
}

/// What was chosen from the box.
#[derive(Clone)]
pub(super) enum Choice {
    /// The words as typed.
    Typed,
    /// One of the suggested completions.
    Words(String),
    Result(Box<Item>),
}

/// The row at `place`, counting the words first and then the results.
fn at_row(found: &Suggestions, place: usize) -> Option<Choice> {
    match found.queries.get(place) {
        Some(completion) => Some(Choice::Words(completion.text.clone())),
        None => {
            let item = found.items.get(place - found.queries.len())?;
            Some(Choice::Result(Box::new(item.clone())))
        }
    }
}

#[component]
pub fn SearchField(
    ask: Callback<String>,
    /// Only YouTube Music offers completions.
    suggests: bool,
) -> Element {
    let runtime = use_runtime();
    let nav = use_nav();
    let mut typed = use_context::<SearchText>().typed;
    let mut field = use_context::<SearchBox>().0;
    let mut open = use_signal(|| false);
    let mut active = use_signal(|| None::<usize>);

    let found = use_resource({
        let runtime = runtime.clone();
        move || {
            let text = typed().trim().to_owned();
            let wanted = open() && suggests && !text.is_empty();
            let online = runtime.online().clone();
            async move {
                if !wanted {
                    return None;
                }
                // Wait for a pause in typing instead of asking on every letter.
                tokio::time::sleep(Duration::from_millis(180)).await;
                tokio::task::spawn_blocking(move || online.youtube()?.suggestions(&text))
                    .await
                    .ok()?
                    .ok()
            }
        }
    });
    let found: Rc<Suggestions> = Rc::new(found().flatten().unwrap_or_default());
    let count = found.queries.len() + found.items.len();
    let shown = open() && suggests && !typed().trim().is_empty() && count > 0;

    // Enter or click. Does nothing if the row disappeared under the pointer.
    let pick = use_callback(move |choice: Option<Choice>| {
        open.set(false);
        active.set(None);
        match choice {
            Some(Choice::Words(words)) => {
                typed.set(words.clone());
                ask.call(words);
            }
            Some(Choice::Result(item)) => actions::open(&runtime, nav, &item),
            Some(Choice::Typed) => {
                // Read first: asking rewrites the box.
                let words = typed.peek().trim().to_owned();
                ask.call(words);
            }
            None => {}
        }
    });
    let enter = use_callback(move |found: Rc<Suggestions>| {
        let at = *active.peek();
        pick.call(match at {
            Some(place) => at_row(&found, place),
            None => Some(Choice::Typed),
        });
    });
    let (by_key, by_form) = (found.clone(), found.clone());

    rsx! {
        div { class: "relative w-full",
            form {
                class: "relative flex items-center",
                role: "search",
                onsubmit: move |event| {
                    event.prevent_default();
                    enter.call(by_form.clone());
                },
                Icon { name: "Magnifyingglass", size: 15, class: "pointer-events-none absolute left-2.5 text-secondary" }
                input {
                    class: INPUT,
                    r#type: "search",
                    value: "{typed}",
                    placeholder: tr("Artists, Songs, Lyrics, and More"),
                    "aria-label": tr("Search"),
                    role: "combobox",
                    "aria-expanded": "{shown}",
                    autocomplete: "off",
                    spellcheck: "false",
                    onmounted: move |event| field.set(Some(event.data())),
                    oninput: move |event| {
                        typed.set(event.value());
                        open.set(true);
                        active.set(None);
                    },
                    onfocus: move |_| open.set(true),
                    onblur: move |_| {
                        spawn(async move {
                            tokio::time::sleep(Duration::from_millis(120)).await;
                            open.set(false);
                        });
                    },
                    onkeydown: move |event| {
                        keys::stay(event.clone());
                        let at = *active.peek();
                        match event.key() {
                            Key::Named(NamedKey::ArrowDown) if count > 0 => {
                                event.prevent_default();
                                active.set(Some(at.map_or(0, |at| (at + 1).min(count - 1))));
                            }
                            Key::Named(NamedKey::ArrowUp) => {
                                event.prevent_default();
                                active.set(at.and_then(|at| at.checked_sub(1)));
                            }
                            Key::Named(NamedKey::Escape) => open.set(false),
                            Key::Named(NamedKey::Enter) => {
                                event.prevent_default();
                                enter.call(by_key.clone());
                            }
                            _ => {}
                        }
                    },
                }
                if !typed().is_empty() {
                    button {
                        r#type: "button",
                        class: "absolute right-[9px] grid size-4 place-items-center rounded-full bg-tertiary text-page",
                        "aria-label": tr("Clear"),
                        onclick: move |_| {
                            typed.set(String::new());
                            if let Some(input) = field.peek().clone() {
                                spawn(async move {
                                    let _ = input.set_focus(true).await;
                                });
                            }
                        },
                        Icon { name: "Xmark", size: 12 }
                    }
                }
            }
            if shown {
                List { found, active, pick }
            }
        }
    }
}
