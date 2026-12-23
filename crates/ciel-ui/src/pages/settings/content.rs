//! Settings › Content Preference.

use ciel_core::choices;
use dioxus::prelude::*;
use serde_json::json;

use super::{
    kit::{
        CONTROL_ROW, Frame, GROUP, HEADING, INLINE_BUTTON, LinkRow, ROW_DETAIL, ROW_ICON, ROW_TEXT,
        Stored,
    },
    models::ModelRow,
};
use crate::i18n::tr;
use crate::{
    icons::Icon,
    load::Kept,
    nav::{Route, use_nav},
    state::use_runtime,
    ui::{dialog::ConfirmDialog, toast::use_toasts},
};

#[component]
pub fn Content() -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let nav = use_nav();
    let mut resetting = use_signal(|| false);
    rsx! {
        Frame { title: tr("Content Preference"),
            section { class: GROUP,
                Countries {}
                Stored {
                    name: "hideAiMusic",
                    label: tr("Hide AI music"),
                    detail: tr("Hide songs labeled Made with AI, named as AI or that sound made by AI. Reporting a song always hides its artist."),
                    icon: "Sparkles",
                }
                Stored {
                    name: "markAiMusic",
                    label: "Mark AI music",
                    detail: "Adds an AI badge. Listens to each song you play, and can be wrong.",
                    icon: "Sparkles",
                    otherwise: true,
                }
                Stored {
                    name: "preferMusicOnly",
                    label: tr("Prefer Music Only"),
                    detail: tr("Play a video’s song without the picture. Off in Listen Together."),
                    icon: "MusicNote",
                }
            }
            h2 { class: HEADING, "Playlists" }
            section { class: GROUP,
                LinkRow {
                    title: "Playlist Studio",
                    value: "Make one from a description",
                    onclick: move |()| nav.go(Route::Studio),
                }
                LinkRow {
                    title: "Year by Year",
                    value: "Pick a favourite from each year",
                    onclick: move |()| nav.go(Route::YearByYear),
                }
                // The text model Studio ranks with.
                ModelRow { at: 3 }
            }
            section { class: "{GROUP} mt-3",
                Stored {
                    name: "hideTopPicks",
                    label: tr("Hide Top Picks"),
                    detail: tr("Home starts with your shelves."),
                    icon: "SquareGrid2x2Fill",
                }
                Stored {
                    name: "hideMoods",
                    label: tr("Hide moods"),
                    detail: tr("No mood buttons on Home."),
                    icon: "DotRadiowavesLeftAndRight",
                }
                Stored {
                    name: "hideHomeChips",
                    label: tr("Hide the category buttons"),
                    detail: tr("No filter buttons above Home."),
                    icon: "ListBullet",
                }
                Stored {
                    name: "homeSpeedDial",
                    label: tr("Listen again grid"),
                    detail: tr("Put YouTube’s Listen again in a grid at the top of Home."),
                    icon: "SquareGrid2x2Fill",
                }
                button {
                    r#type: "button",
                    class: "{CONTROL_ROW} w-full text-start",
                    onclick: move |_| resetting.set(true),
                    span { class: ROW_ICON, "aria-hidden": "true", Icon { name: "ArrowCounterclockwise", size: 18 } }
                    span { class: ROW_TEXT,
                        span { {tr("Reset music taste")} }
                        span { class: ROW_DETAIL, {tr("Forget the artists you picked and your recent radio stations, so Top picks starts again.")} }
                    }
                }
            }
            if resetting() {
                ConfirmDialog {
                    title: tr("Reset your music taste?"),
                    description: tr("Can’t be undone. Forgets picked artists and recent stations. Likes stay."),
                    confirm: tr("Reset"),
                    onconfirm: move |()| {
                        for key in ["seedArtists", "radioStations"] {
                            runtime.online().keep(key, json!([]));
                        }
                        resetting.set(false);
                        toasts.say(tr("Music taste reset"));
                    },
                    oncancel: move |()| resetting.set(false),
                }
            }
        }
    }
}

/// Home and Explore as these countries see them.
#[component]
fn Countries() -> Element {
    let runtime = use_runtime();
    let kept = use_context::<Kept>();
    let mut chosen = use_signal(choices::feed_countries);
    let mut search = use_signal(String::new);
    let mut open = use_signal(|| false);
    let keep = use_callback(move |countries: Vec<String>| {
        runtime
            .online()
            .keep(choices::COUNTRIES_KEY, json!(countries));
        choices::set_feed_countries(countries.clone());
        // Pages already loaded were for the old countries.
        kept.borrow_mut().clear();
        chosen.set(countries);
    });
    let wanted = search().trim().to_lowercase();
    let names: Vec<&str> = choices::countries()
        .filter(|(code, _)| chosen.read().iter().any(|c| c == code))
        .map(|(_, name)| name)
        .collect();
    let summary = match names.is_empty() {
        true => tr("Automatic · where YouTube sees this computer").to_owned(),
        false => names.join(", "),
    };
    let found: Vec<(&str, &str)> = choices::countries()
        .filter(|(code, name)| format!("{name} {code}").to_lowercase().contains(&wanted))
        .collect();
    rsx! {
        div { class: "px-4 py-3",
            button {
                r#type: "button",
                class: "flex w-full items-center gap-3 text-start",
                "aria-expanded": "{open}",
                onclick: move |_| {
                    let was = *open.peek();
                    open.set(!was);
                },
                span { class: ROW_ICON, "aria-hidden": "true", Icon { name: "Globe", size: 18 } }
                span { class: ROW_TEXT,
                    span { {tr("Feed countries")} }
                    span { class: ROW_DETAIL, "{summary}" }
                }
                span { class: "type-callout text-secondary", if open() { {tr("Done")} } else { {tr("Edit")} } }
            }
            if open() {
                div { class: "mt-3 space-y-2",
                    p { class: "type-callout text-secondary", {tr("Countries for Home, Explore and Radio. Reset uses your device’s region.")} }
                    button {
                        r#type: "button",
                        class: "{INLINE_BUTTON} inline-flex items-center gap-2 disabled:opacity-50",
                        "aria-label": tr("Reset countries"),
                        disabled: chosen.read().is_empty() && search().is_empty(),
                        onclick: move |_| {
                            keep.call(Vec::new());
                            search.set(String::new());
                        },
                        Icon { name: "ArrowCounterclockwise", size: 15 }
                        " Reset"
                    }
                    input {
                        class: "w-full rounded-lg bg-quaternary px-3 py-2 text-primary outline-none focus-visible:ring-2 focus-visible:ring-key",
                        r#type: "search",
                        "aria-label": tr("Search countries"),
                        placeholder: tr("Search countries"),
                        value: "{search}",
                        onkeydown: crate::keys::stay,
                        oninput: move |event| search.set(event.value()),
                    }
                    div { class: "max-h-64 overflow-y-auto", role: "group", "aria-label": tr("Countries"),
                        for (code, name) in found.clone() {
                            label { key: "{code}", class: "flex cursor-pointer items-center gap-3 rounded-lg px-2 py-1.5 hover:bg-quaternary",
                                input {
                                    r#type: "checkbox",
                                    class: "size-4 accent-key",
                                    checked: chosen.read().iter().any(|c| c == code),
                                    onkeydown: crate::keys::stay,
                                    onchange: move |event| {
                                        let mut countries = chosen.peek().clone();
                                        countries.retain(|c| c != code);
                                        if event.checked() {
                                            countries.push(code.to_owned());
                                        }
                                        keep.call(countries);
                                    },
                                }
                                span { class: "flex-1", "{name}" }
                                span { class: "type-callout text-secondary", "{code}" }
                            }
                        }
                        if found.is_empty() {
                            p { class: "p-2 type-callout text-secondary", {tr("No countries found.")} }
                        }
                    }
                }
            }
        }
    }
}
