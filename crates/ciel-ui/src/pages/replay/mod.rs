//! Replay: what was played on this computer.

mod backdrop;
mod cards;
mod content;
mod poster;
mod share;
mod story;

pub use story::Story;

use ciel_core::{
    player::{Source, SourceKind},
    replay::{Period, Row, Summary, thousands},
};
use dioxus::prelude::*;

use self::{cards::StoryPage, share::Share};
use crate::i18n::{fill, tr};
use crate::{
    icons::Icon,
    pages::Header,
    state::use_runtime,
    ui::dialog::{Dialog, DialogButton},
};

const PERIODS: [(Period, &str); 4] = [
    (Period::Week, "This week"),
    (Period::Month, "This month"),
    (Period::Year, "This year"),
    (Period::All, "All time"),
];
const SHOWN: usize = 20;

/// "42 min", "3 hr 5 min", and past a day back to minutes: "1,500 min".
fn listening(ms: u64) -> String {
    let minutes = ms / 60_000;
    match minutes {
        0..60 => fill("{minutes} min", &[("minutes", &minutes)]),
        60..1440 => fill(
            "{hours} hr {minutes} min",
            &[("hours", &(minutes / 60)), ("minutes", &(minutes % 60))],
        ),
        _ => fill("{minutes} min", &[("minutes", &thousands(minutes))]),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Songs,
    Artists,
    Albums,
}

impl Kind {
    fn title(self) -> &'static str {
        match self {
            Kind::Songs => tr("Top songs"),
            Kind::Artists => tr("Top artists"),
            Kind::Albums => tr("Top albums"),
        }
    }
}

/// Plays these rows' songs from `at`.
fn play(runtime: &ciel_runtime::Runtime, rows: &[Row], at: usize, title: &str) {
    let source = Source {
        title: title.to_owned(),
        kind: SourceKind::Other,
        id: None,
    };
    let tracks = rows.iter().map(|row| row.track.track()).collect();
    runtime.play_list(tracks, at, source);
}

/// The songs heard of one artist or one album.
fn of_group(summary: &Summary, kind: Kind, row: &Row) -> Vec<Row> {
    let songs = summary.songs.iter();
    songs
        .filter(|song| match kind {
            Kind::Artists => song.track.artist.trim().to_lowercase() == row.key,
            _ => match &song.track.album_id {
                Some(id) if !id.is_empty() => *id == row.key,
                _ => song.track.album == row.track.album && song.track.artist == row.track.artist,
            },
        })
        .cloned()
        .collect()
}

#[component]
pub fn Replay() -> Element {
    let runtime = use_runtime();
    let mut period = use_signal(|| Period::All);
    let mut cleared = use_signal(|| 0_u32);
    let mut confirming = use_signal(|| false);
    let mut story = use_signal(|| None::<StoryPage>);
    let mut sharing = use_signal(|| false);
    let group = use_signal(|| None::<(Kind, Row)>);
    // Added up when the page opens, the period changes or the history is cleared.
    let summary = use_memo(move || {
        cleared();
        runtime.replay().summary(period())
    });
    let summary = summary.read().clone();
    let clearing = use_runtime();
    rsx! {
        Header { title: tr("Wrapped"), back: true }
        div { class: "mx-(--body-gutter) mt-5 pb-12",
            div { class: "mb-6 flex flex-wrap gap-2", "aria-label": tr("Wrapped period"),
                for (value, name) in PERIODS.map(|(value, name)| (value, tr(name))) {
                    button { key: "{name}", "aria-pressed": "{period() == value}",
                        class: "rounded-pill px-4 py-2 type-callout-emphasized",
                        class: if period() == value { "bg-pill-bg text-pill" } else { "bg-quinary text-primary" },
                        onclick: move |_| period.set(value),
                        "{name}"
                    }
                }
            }
            if summary.total_ms == 0 {
                div { class: "rounded-2xl bg-quinary p-6",
                    h2 { class: "type-title-2-emphasized", {tr("No listening activity yet")} }
                    p { class: "mt-2 text-secondary", {tr("Play music on this device to build your Wrapped for this period.")} }
                }
            } else {
                div { class: "my-5 flex flex-wrap gap-3",
                    button { r#type: "button", class: "inline-flex h-9 items-center gap-2 rounded-pill bg-pill-bg px-5 type-body-emphasized text-pill enabled:hover:opacity-90",
                        onclick: move |_| story.set(Some("intro")),
                        Icon { name: "PlayFill", size: 18 }
                        {tr(" Play your Wrapped")}
                    }
                    button { r#type: "button", class: "inline-flex h-9 items-center gap-2 rounded-pill bg-quinary px-5 type-body-emphasized text-primary hover:bg-quaternary",
                        onclick: move |_| sharing.set(true),
                        Icon { name: "SquareAndArrowUp", size: 18 }
                        {tr(" Share summary")}
                    }
                }
                for (kind, rows) in [
                    (Kind::Songs, summary.songs.clone()),
                    (Kind::Artists, summary.artists.clone()),
                    (Kind::Albums, summary.albums.clone()),
                ] {
                    if !rows.is_empty() {
                        Ranks { key: "{kind.title()}", kind, rows, group }
                    }
                }
                button { class: "mt-8 text-red underline", onclick: move |_| confirming.set(true), {tr("Clear local Wrapped history")} }
            }
        }
        if let Some(start) = story() {
            if summary.total_ms > 0 {
                Story { key: "{start}", summary: summary.clone(), period: period(), start, onclose: move |()| story.set(None) }
            }
        }
        if sharing() {
            Share { summary: summary.clone(), period: period(), onclose: move |()| sharing.set(false) }
        }
        if let Some((kind, row)) = group() {
            Group { title: row.title.clone(), songs: of_group(&summary, kind, &row), group }
        }
        if confirming() {
            Dialog {
                title: tr("Clear Wrapped history?"),
                description: tr("This removes listening statistics stored on this device."),
                onclose: move |()| confirming.set(false),
                actions: rsx! {
                    DialogButton { onclick: move |()| confirming.set(false), {tr("Cancel")} }
                    DialogButton { primary: true,
                        onclick: move |()| {
                            if let Err(problem) = clearing.replay().clear() {
                                eprintln!("replay: {problem:#}");
                            }
                            cleared += 1;
                            confirming.set(false);
                        },
                        {tr("Clear")}
                    }
                },
            }
        }
    }
}

#[component]
fn Ranks(kind: Kind, rows: Vec<Row>, group: Signal<Option<(Kind, Row)>>) -> Element {
    let runtime = use_runtime();
    rsx! {
        section { class: "mt-8",
            h2 { class: "mb-3 type-header-emphasized", "{kind.title()}" }
            ol { class: "max-w-3xl",
                for (place, row) in rows.iter().take(SHOWN).cloned().enumerate() {
                    li { key: "{row.key}",
                        button { class: "flex w-full items-center gap-3 rounded-xl px-3 py-2 text-left hover:bg-quinary",
                            onclick: {
                                let (runtime, rows, row) = (runtime.clone(), rows.clone(), row);
                                move |_| match kind {
                                    Kind::Songs => play(&runtime, &rows, place, kind.title()),
                                    _ => group.set(Some((kind, row.clone()))),
                                }
                            },
                            span { class: "w-6 text-center text-secondary", "{place + 1}" }
                            if let Some(art) = row.artwork.clone() {
                                img { src: "{art}", alt: "", loading: "lazy", referrerpolicy: "no-referrer", class: "size-12 rounded-md object-cover" }
                            }
                            span { class: "min-w-0 flex-1",
                                span { class: "block truncate type-body-emphasized", "{row.title}" }
                                if let Some(line) = row.subtitle.clone() {
                                    span { class: "block truncate text-secondary", "{line}" }
                                }
                            }
                            span { class: "text-secondary", "{listening(row.ms)}" }
                        }
                    }
                }
            }
        }
    }
}

/// An artist's or an album's songs, to play.
#[component]
fn Group(title: String, songs: Vec<Row>, group: Signal<Option<(Kind, Row)>>) -> Element {
    let runtime = use_runtime();
    let heading = title.clone();
    rsx! {
        Dialog {
            title: heading,
            description: "",
            onclose: move |()| group.set(None),
            actions: rsx! {
                DialogButton { onclick: move |()| group.set(None), {tr("Close")} }
            },
            div { class: "flex flex-col",
                for (place, row) in songs.iter().cloned().enumerate() {
                    button { key: "{row.key}", class: "rounded-lg px-3 py-2 text-left hover:bg-quinary",
                        onclick: {
                            let (runtime, songs, title) = (runtime.clone(), songs.clone(), title.clone());
                            move |_| {
                                play(&runtime, &songs, place, &title);
                                group.set(None);
                            }
                        },
                        span { class: "block type-body-emphasized", "{row.title}" }
                        span { class: "text-secondary", "{listening(row.ms)}" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listening_reads_as_the_web_writes_it() {
        assert_eq!(listening(30_000), "0 min");
        assert_eq!(listening(42 * 60_000), "42 min");
        assert_eq!(listening(185 * 60_000), "3 hr 5 min");
        assert_eq!(listening(1500 * 60_000), "1,500 min");
    }
}
