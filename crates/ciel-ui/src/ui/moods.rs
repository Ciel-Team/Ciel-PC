//! Ciel's mood tiles.

use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering::Relaxed},
};

use chrono::{Datelike, Timelike};
use ciel_core::{
    choices::feed_countries,
    moods::{self, Mood, When},
    player::SourceKind,
};
use ciel_runtime::Runtime;
use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::{
    actions,
    look::Looks,
    nav::Route,
    state::{Heard, use_runtime},
    style,
    ui::{
        mood_art,
        shelf::{SECTION, Scroller, ShelfTitle},
        toast::{Toasts, use_toasts},
    },
};

/// What the person says they are doing, from the Moods page.
pub static ACTIVITY: GlobalSignal<String> = Signal::global(|| tr("Automatic").to_owned());

/// Only the last card asked for plays.
static ASKED: AtomicU64 = AtomicU64::new(0);

pub fn ask() -> u64 {
    ASKED.fetch_add(1, Relaxed) + 1
}

pub fn still_asked(request: u64) -> bool {
    ASKED.load(Relaxed) == request
}

pub fn now() -> When {
    let now = chrono::Local::now();
    When {
        year: now.year(),
        month: now.month(),
        day: now.day(),
        weekday: now.weekday().num_days_from_sunday(),
        hour: now.hour(),
    }
}

/// The feed's countries, or this computer's, used to decide the season.
fn countries() -> Vec<String> {
    let chosen = feed_countries();
    if chosen.is_empty() {
        return ciel_platform::locale::country()
            .map(|(code, _)| code)
            .into_iter()
            .collect();
    }
    chosen
}

/// Seven moods for now; the station playing says what is being done.
pub fn suggested(heard: Heard) -> Vec<&'static Mood> {
    let (entries, at) = &*heard.queue.read();
    let source = entries.get(*at).and_then(|entry| entry.source.as_ref());
    let activity = source
        .filter(|source| source.kind == SourceKind::Radio)
        .map(|source| match &source.id {
            Some(id) if moods::mood(id).is_some() => id.clone(),
            _ => source.title.clone(),
        })
        .unwrap_or_default();
    // What the person says they are doing counts before what the station suggests.
    let said = ACTIVITY();
    let activity = match said.as_str() {
        "Automatic" => activity,
        _ => said,
    };
    moods::suggested(now(), &activity, &countries())
}

fn hex(rgb: u32) -> String {
    format!("#{rgb:06X}")
}

pub fn eyebrow(mood: &Mood) -> String {
    hex(mood.eyebrow)
}

/// A mood's drawing on its colour.
#[component]
pub fn MoodArt(id: &'static str, #[props(default)] portrait: bool) -> Element {
    let Some(mood) = moods::mood(id) else {
        return rsx! {};
    };
    let shape = if portrait {
        "live-mood-art live-mood-portrait"
    } else {
        "live-mood-art"
    };
    let emblem = mood_art::emblem(id);
    rsx! {
        span {
            class: shape,
            "aria-hidden": "true",
            style: "background-color:{hex(mood.background)};color:{hex(mood.stroke)};--mood-duration:{mood.duration}ms",
            svg {
                class: "live-mood-emblem",
                view_box: "0 0 140 140",
                fill: "none",
                stroke: "currentColor",
                stroke_width: "2",
                "stroke-linecap": "round",
                "stroke-linejoin": "round",
                g { transform: "translate(20 20)", dangerous_inner_html: "{emblem}" }
            }
        }
    }
}

#[component]
pub fn Brand() -> Element {
    rsx! { img { class: "live-card-brand", src: "{*style::LOGO}", alt: "", draggable: "false" } }
}

/// Plays a mood's mix, unless something else was asked for meanwhile.
pub async fn play(runtime: Arc<Runtime>, toasts: Toasts, mood: &'static Mood) {
    let request = ask();
    let online = runtime.online().clone();
    let got = tokio::task::spawn_blocking(move || moods::mix(&online.youtube()?, mood)).await;
    if !still_asked(request) {
        return;
    }
    match got {
        Ok(Ok(tracks)) => {
            let from = actions::source(mood.title, SourceKind::Radio, Some(mood.id));
            runtime.play_list(tracks, 0, from);
        }
        _ => toasts.say(fill("Couldn’t load {name}", &[("name", &mood.title)])),
    }
}

#[component]
pub fn MoodTile(id: &'static str) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let Looks(looks) = use_context();
    let mut loading = use_signal(|| false);
    let Some(mood) = moods::mood(id) else {
        return rsx! {};
    };
    let motion = if looks.read().reduce_motion {
        "off"
    } else {
        "on"
    };
    rsx! {
        button {
            r#type: "button",
            class: "live-mood-tile",
            "data-motion": motion,
            "aria-label": fill("Play {title} mood", &[("title", &mood.title)]),
            "aria-busy": "{loading}",
            onclick: move |_| {
                let runtime = runtime.clone();
                async move {
                    if loading() {
                        return;
                    }
                    loading.set(true);
                    play(runtime, toasts, mood).await;
                    loading.set(false);
                }
            },
            span { class: "live-mood-square",
                MoodArt { id }
                Brand {}
            }
            span { class: "live-mood-title",
                if loading() {
                    {tr("Starting…")}
                } else {
                    "{mood.title}"
                }
            }
        }
    }
}

#[component]
pub fn MoodShelf() -> Element {
    let heard = use_context::<Heard>();
    let shown = suggested(heard);
    rsx! {
        section { class: SECTION, "aria-label": tr("Moods"),
            ShelfTitle { title: tr("Moods"), to: Route::Moods }
            Scroller { kind: "square", class: "live-mood-scroll",
                for mood in shown {
                    li { key: "{mood.id}",
                        MoodTile { id: mood.id }
                    }
                }
            }
        }
    }
}
