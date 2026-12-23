//! What each story page shows.

use chrono::Local;
use ciel_core::{
    pictures::sized,
    replay::{Period, Row, Summary, thousands},
};
use dioxus::prelude::*;

use super::{cards, cards::StoryPage, listening};
use crate::i18n::tr;

/// Left and top in percent, size in pixels, rotation in degrees.
const SQUARES: [(u32, u32, u32, i32); 3] = [(26, 34, 168, -3), (5, 10, 88, -9), (62, 4, 72, 7)];
const CIRCLES: [(u32, u32, u32, i32); 3] = [(2, 62, 62, 0), (70, 34, 76, 0), (44, 78, 66, 0)];
const TURNS: [i32; 2] = [-4, 4];

fn plays(n: u32) -> String {
    let word = if n == 1 { "play" } else { "plays" };
    format!("{} {word}", thousands(n.into()))
}

#[component]
pub fn Content(summary: Summary, period: Period, page: StoryPage) -> Element {
    let label = period.label(Local::now());
    let [before, focus, after] = cards::headline(&summary, page, &label, period == Period::Week);
    let rows = match page {
        "songs" => Some(summary.songs.clone()),
        "artists" => Some(summary.artists.clone()),
        "albums" => Some(summary.albums.clone()),
        _ => None,
    };
    rsx! {
        div { class: "flex min-h-0 flex-1 flex-col",
            h2 { class: "replay-story-heading text-[30px] font-semibold leading-[37px] text-white/65",
                "{before}"
                strong { class: "font-extrabold text-white", "{focus}" }
                "{after}"
            }
            if page == "intro" || page == "minutes" {
                div { class: "min-h-2 flex-1" }
                Collage { art: cards::collage(&summary) }
                div { class: "min-h-2 flex-1" }
                p { class: "text-base text-white/60", {cards::note(&summary, page)} }
            }
            if let Some(rows) = rows {
                Leaderboard { rows, circular: page == "artists" }
            }
            if page == "habits" {
                div { class: "flex-1" }
                for (value, label) in cards::habits(&summary) {
                    div { key: "{label}", class: "mb-[22px]",
                        div { class: "text-[26px] font-extrabold", "{value}" }
                        div { class: "text-sm text-white/60", "{label}" }
                    }
                }
            }
            if page == "summary" {
                div { class: "replay-summary-grid mt-5",
                    for (label, value) in cards::recap(&summary) {
                        div { key: "{label}", class: "flex items-center py-[9px]",
                            span { class: "w-24 flex-none text-sm text-white/50", "{label}" }
                            strong { class: "truncate font-bold", "{value}" }
                        }
                    }
                }
                div { class: "flex-1" }
                p { class: "text-white/55", {tr("Tap Share to make a picture.")} }
            }
        }
    }
}

/// Up to three covers and three faces: scattered in a narrow window, in a row in a wide
/// one.
#[component]
fn Collage(art: Vec<(String, bool)>) -> Element {
    let placed = |round: bool| {
        let places = if round { CIRCLES } else { SQUARES };
        let pictures = art.iter().filter(move |(_, is_round)| *is_round == round);
        pictures.map(|(url, _)| url.clone()).zip(places).enumerate()
    };
    rsx! {
        div { class: "replay-collage-narrow relative h-[300px] w-full flex-none", "aria-hidden": "true",
            for round in [false, true] {
                for (i, (url, (x, y, size, angle))) in placed(round) {
                    img { key: "{url}", src: "{sized(&url, size)}", alt: "", referrerpolicy: "no-referrer",
                        class: "absolute object-cover shadow-[0_10px_22px_#0008]",
                        class: if round { "rounded-full" } else { "rounded-[4px]" },
                        style: "left:{x}%;top:{y}%;width:{size}px;height:{size}px;transform:rotate({angle}deg);z-index:{u8::from(i == 0)}",
                    }
                }
            }
        }
        div { class: "replay-collage-wide", "aria-hidden": "true",
            for (i, (url, round)) in art.iter().take(5).enumerate() {
                img { key: "{url}", src: "{sized(url, 400)}", alt: "", referrerpolicy: "no-referrer",
                    class: "replay-wide-art object-cover",
                    class: if *round { "rounded-full" } else { "rounded-[14px]" },
                    transform: "rotate({TURNS[i % 2]}deg)",
                }
            }
        }
    }
}

#[component]
fn Cover(title: String, art: Option<String>, circular: bool, size: u32) -> Element {
    let shape = if circular {
        "rounded-full"
    } else {
        "rounded-[10px]"
    };
    let first: String = title.chars().take(1).flat_map(char::to_uppercase).collect();
    rsx! {
        span { class: "grid flex-none place-items-center overflow-hidden bg-white/10 font-extrabold {shape}",
            width: "{size}px", height: "{size}px",
            if let Some(art) = art {
                img { src: "{sized(&art, size)}", alt: "", referrerpolicy: "no-referrer", class: "size-full object-cover" }
            } else {
                "{first}"
            }
        }
    }
}

#[component]
fn Leaderboard(rows: Vec<Row>, circular: bool) -> Element {
    let Some(lead) = rows.first().cloned() else {
        return rsx! {};
    };
    rsx! {
        div { class: "replay-leaderboard flex min-h-0 flex-1 flex-col",
            div { class: "replay-lead mt-[18px] flex items-center gap-4",
                span { class: "replay-lead-cover",
                    Cover { title: lead.title.clone(), art: lead.artwork.clone(), circular, size: 116 }
                }
                div { class: "min-w-0",
                    div { class: "line-clamp-3 text-[26px] font-extrabold leading-[30px]", "{lead.title}" }
                    if let Some(line) = lead.subtitle.clone() {
                        div { class: "truncate text-base text-white/70", "{line}" }
                    }
                    div { class: "mt-1 text-sm text-white/55", "{listening(lead.ms)} · {plays(lead.plays)}" }
                }
            }
            div { class: "replay-ranks flex flex-1 flex-col justify-end",
                for (i, row) in rows.iter().enumerate().take(5).skip(1) {
                    div { key: "{row.key}", class: "replay-rank flex items-center gap-3 py-1.5",
                        span { class: "w-7 flex-none text-base font-extrabold text-white/45", "{i + 1}" }
                        Cover { title: row.title.clone(), art: row.artwork.clone(), circular, size: 36 }
                        span { class: "min-w-0 flex-1 truncate font-semibold text-white/90", "{row.title}" }
                        span { class: "text-xs text-white/50", "{listening(row.ms)}" }
                    }
                }
            }
        }
    }
}
