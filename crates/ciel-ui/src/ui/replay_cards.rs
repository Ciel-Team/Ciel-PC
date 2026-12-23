//! The card-style highlights on Replay.

use chrono::{Local, TimeZone};
use ciel_core::replay::{Period, Summary, listening, thousands};
use dioxus::prelude::*;

use serde_json::Value;

use crate::i18n::tr;
use crate::{
    look::Looks,
    pages::{party::NICKNAME, replay::Story},
    state::use_runtime,
    ui::ribbon,
};

struct Highlight {
    /// The story page it opens.
    page: &'static str,
    label: &'static str,
    value: String,
    detail: String,
}

fn plays(n: u32) -> String {
    let word = if n == 1 { "play" } else { "plays" };
    format!("{} {word}", thousands(n.into()))
}

fn highlights(summary: &Summary, period: Period) -> Vec<Highlight> {
    if summary.total_ms == 0 {
        return Vec::new();
    }
    let mut cards = vec![Highlight {
        page: "minutes",
        label: tr("Minutes of music"),
        value: thousands(summary.total_ms / 60_000),
        detail: format!("{} · {}", plays(summary.plays), period.label(Local::now())),
    }];
    let subtitle = |row: &Option<String>| row.clone().unwrap_or_default();
    if let Some(song) = summary.songs.first() {
        cards.push(Highlight {
            page: "songs",
            label: tr("Top song"),
            value: song.title.clone(),
            detail: format!("{} · {}", subtitle(&song.subtitle), plays(song.plays)),
        });
    }
    if let Some(artist) = summary.artists.first() {
        cards.push(Highlight {
            page: "artists",
            label: tr("Top artist"),
            value: artist.title.clone(),
            detail: format!("{} · {}", listening(artist.ms), plays(artist.plays)),
        });
    }
    if let Some(album) = summary.albums.first() {
        cards.push(Highlight {
            page: "albums",
            label: tr("Top album"),
            value: album.title.clone(),
            detail: format!("{} · {}", subtitle(&album.subtitle), listening(album.ms)),
        });
    }
    cards
}

#[component]
pub fn ReplayCards(period: Period) -> Element {
    let runtime = use_runtime();
    let mut story = use_signal(|| None::<&'static str>);
    let holder = runtime
        .online()
        .store()
        .settings
        .get(NICKNAME)
        .and_then(Value::as_str)
        .map(str::to_owned);
    let holder = holder
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| tr("Ciel Listener").to_owned());
    let Looks(looks) = use_context();
    let summary = runtime.replay().summary(period);
    let cards = highlights(&summary, period);
    let since = runtime
        .replay()
        .since()
        .and_then(|at| Local.timestamp_millis_opt(at).single())
        .map(|date| date.format("%m/%y").to_string());
    let accent = looks.read().accent.clone();
    let tint = ribbon::tint(&accent);
    rsx! {
        div { class: "replay-card-row flex snap-x snap-mandatory gap-3 overflow-x-auto py-3", "aria-label": tr("Wrapped highlights"),
            for card in cards {
                button {
                    key: "{card.label}",
                    r#type: "button",
                    class: "relative isolate flex aspect-[1.586] w-[min(300px,82vw)] flex-none snap-start flex-col overflow-hidden rounded-[20px] px-[18px] py-4 text-left text-white shadow-[0_8px_16px_rgba(0,0,0,.25)] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-key",
                    onclick: move |_| story.set(Some(card.page)),
                    div { "aria-hidden": "true", class: "pointer-events-none overflow-hidden bg-[#02040a] absolute inset-0", "data-ribbon": "{tint}" }
                    span { "aria-hidden": "true", class: "absolute inset-0 bg-[linear-gradient(rgba(0,0,0,.18),rgba(0,0,0,.30)_55%,rgba(0,0,0,.55))]" }
                    span { class: "relative flex items-start justify-between gap-2",
                        span { class: "text-[11px] font-bold uppercase leading-[13px] tracking-[1.4px] text-white/75", {tr("How you listened")} }
                        span { "aria-hidden": "true", class: "replay-card-logo h-[22px] w-[34px] flex-none" }
                    }
                    span { class: "flex-1" }
                    span { class: "replay-emboss relative line-clamp-2 text-[27px] font-extrabold leading-[30px] tracking-tight", "{card.value}" }
                    span { class: "relative text-[11px] font-bold uppercase leading-4 tracking-[1.8px] text-white/65", "{card.label}" }
                    span { class: "flex-[.85]" }
                    span { class: "relative flex items-end justify-between gap-2",
                        span { class: "min-w-0",
                            span { class: "replay-emboss block truncate font-mono text-[13px] font-semibold uppercase tracking-[1.6px]", "{holder}" }
                            if !card.detail.is_empty() {
                                span { class: "block truncate text-[11px] text-white/60", "{card.detail}" }
                            }
                        }
                        if let Some(since) = since.clone() {
                            span { class: "flex-none text-right",
                                span { class: "block text-[7px] font-medium uppercase leading-2 tracking-[.8px] text-white/55", {tr("Listening since")} }
                                span { class: "replay-emboss block font-mono text-[12px] font-semibold tracking-[1.6px]", "{since}" }
                            }
                        }
                    }
                }
            }
        }
        if let Some(start) = story() {
            Story { key: "{start}", summary: summary, period, start, onclose: move |()| story.set(None) }
        }
    }
}
