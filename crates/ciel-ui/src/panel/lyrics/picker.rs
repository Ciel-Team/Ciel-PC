//! Which provider these lyrics are from, and what the others found.

use std::sync::{Arc, Mutex};

use ciel_core::lyrics::{Source, State};
use dioxus::prelude::*;

use super::karaoke::KaraokeControl;
use crate::i18n::tr;
use crate::{
    icons::Icon,
    pages::settings::lyric_sources::LyricSources,
    ui::{
        controls::PillLoader,
        popover::{MenuHeader, MenuItem, MenuSeparator, Popover},
    },
};

/// Each provider's search status, reported from the search threads.
#[derive(Clone, Default)]
pub struct Asked(Arc<Mutex<Vec<(Source, State)>>>);

impl Asked {
    pub fn clear(&self) {
        if let Ok(mut told) = self.0.lock() {
            told.clear();
        }
    }

    pub fn tell(&self, source: Source, state: State) {
        if let Ok(mut told) = self.0.lock() {
            told.retain(|(one, _)| *one != source);
            told.push((source, state));
        }
    }

    fn of(&self, source: Source) -> Option<State> {
        let told = self.0.lock().ok()?;
        let (_, state) = told.iter().find(|(one, _)| *one == source)?;
        Some(*state)
    }
}

impl PartialEq for Asked {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// Shown on hover over the panel, or faintly above the full-screen lyrics.
#[component]
pub fn Picker(
    current: Option<Source>,
    picked: Signal<Option<Source>>,
    asked: Asked,
    sources: Vec<Source>,
    full: bool,
    singable: bool,
) -> Element {
    let mut open = use_signal(|| false);
    let label = current.map_or(tr("Lyrics"), |source| source.about().0);
    let mut editing = use_signal(|| false);
    let mut settings = move || {
        open.set(false);
        editing.set(true);
    };
    let outer = if full {
        "flex items-center justify-between pb-1 opacity-0 transition-opacity duration-200 group-hover/panel:opacity-100 [@media(hover:none)]:opacity-100 focus-within:opacity-100".to_owned()
    } else {
        // Clear of the window's own buttons.
        let top = if cfg!(target_os = "macos") {
            "top-0"
        } else {
            "top-11"
        };
        format!("pointer-events-none absolute inset-x-0 {top} z-10 flex justify-center px-4 pt-1.5")
    };
    let capsule = if full {
        "contents"
    } else {
        "liquid-glass relative flex items-center gap-1 rounded-pill p-1 opacity-0 scale-[0.98] transition-[opacity,scale] duration-200 ease-in-out group-hover/panel:pointer-events-auto group-hover/panel:opacity-100 group-hover/panel:scale-100 focus-within:pointer-events-auto focus-within:opacity-100 focus-within:scale-100"
    };
    rsx! {
        div { class: "{outer}",
            div { class: capsule,
                button {
                    class: "inline-flex h-7 items-center gap-1 rounded-pill px-2.5 type-callout-emphasized text-secondary transition-colors hover:bg-quinary hover:text-primary",
                    "aria-haspopup": "menu",
                    onclick: move |_| open.set(true),
                    span { "{label}" }
                    Icon { name: "ChevronDown", size: 14 }
                }
                if singable {
                    KaraokeControl {}
                }
                button {
                    class: "grid size-7 place-items-center rounded-pill text-secondary transition-colors hover:bg-quinary hover:text-primary",
                    "aria-label": tr("Lyric settings"),
                    onclick: move |_| settings(),
                    Icon { name: "SliderHorizontal3", size: 16 }
                }
                if open() {
                    Popover { place: "below-start", label: tr("Lyrics provider"), onclose: move |()| open.set(false),
                        MenuItem {
                            checked: picked().is_none(),
                            onselect: move |()| {
                                open.set(false);
                                picked.set(None);
                            },
                            {tr("Best available")}
                        }
                        MenuSeparator {}
                        MenuHeader { {tr("Providers")} }
                        for source in sources {
                            MenuItem {
                                key: "{source.about().0}",
                                checked: picked() == Some(source),
                                trailing: asked.of(source).map(answer),
                                onselect: move |()| {
                                    open.set(false);
                                    picked.set(Some(source));
                                },
                                "{source.about().0}"
                            }
                        }
                        MenuSeparator {}
                        MenuItem { onselect: move |()| settings(), {tr("Lyric Settings…")} }
                    }
                }
            }
        }
        // Placed outside the capsule so the dialog is not hidden with it.
        if editing() {
            LyricSources { onclose: move |()| editing.set(false) }
        }
    }
}

fn answer(state: State) -> Element {
    match state {
        State::Asked => rsx! { PillLoader { size: 13 } },
        State::Found => rsx! { Icon { name: "Checkmark", size: 13 } },
        State::Missing => rsx! { Icon { name: "Minus", size: 13 } },
    }
}
