//! Year by Year, as on the phone: pick a favourite song from each year, and the winners
//! make a playlist.

use chrono::{Datelike, Local};
use ciel_core::{model::Track, player::SourceKind};
use ciel_runtime::{
    own_library,
    year_by_year::{self, Challenge},
};
use dioxus::prelude::*;

use crate::{
    actions,
    pages::settings::kit::{
        CONTROL_ROW, GROUP, INPUT, PRIMARY_BUTTON, ROW, ROW_DETAIL, ROW_TEXT, SECONDARY_BUTTON,
    },
    state::use_runtime,
    ui::{dialog::ConfirmDialog, header::PageHeader},
};

const FIRST_YEAR: i32 = 1950;
const COLUMN: &str = "mx-(--body-gutter) mt-4 mb-[120px] flex max-w-[720px] flex-col gap-3";

#[component]
pub fn YearByYear() -> Element {
    let runtime = use_runtime();
    let mut open = use_signal(|| None::<String>);
    match open().filter(|id| year_by_year::get(runtime.online(), id).is_some()) {
        Some(id) => rsx! {
            Game { key: "{id}", id: id.clone(), onclose: move |()| open.set(None) }
        },
        None => rsx! {
            Challenges { onopen: move |id| open.set(Some(id)) }
        },
    }
}

/// A new challenge's settings, and the ones already started.
#[component]
fn Challenges(onopen: EventHandler<String>) -> Element {
    let runtime = use_runtime();
    let now = Local::now().year();
    let start = use_signal(|| 2000);
    let end = use_signal(move || now);
    let per_year = use_signal(|| 10);
    let mut genre = use_signal(String::new);
    let starting = runtime.clone();
    let numbers = [
        ("Starting year", start, FIRST_YEAR, now),
        ("Ending year", end, FIRST_YEAR, now),
        ("Songs per year", per_year, 3, 20),
    ];
    rsx! {
        PageHeader { title: "Year by Year", back: true }
        div { class: COLUMN,
            p { class: "type-callout text-secondary",
                "Pick a favourite song from each year. Winners join the playlist."
            }
            section { class: GROUP,
                for (label, mut value, low, high) in numbers {
                    label { key: "{label}", class: CONTROL_ROW,
                        span { "{label}" }
                        input {
                            class: INPUT,
                            r#type: "number",
                            min: "{low}",
                            max: "{high}",
                            value: "{value}",
                            onkeydown: crate::keys::stay,
                            onchange: move |event| {
                                if let Ok(typed) = event.value().parse::<i32>() {
                                    value.set(typed.clamp(low, high));
                                }
                            },
                        }
                    }
                }
                label { class: CONTROL_ROW,
                    span { "Genre, language or artist" }
                    input {
                        class: INPUT,
                        placeholder: "Optional",
                        maxlength: "40",
                        value: "{genre}",
                        onkeydown: crate::keys::stay,
                        oninput: move |event| genre.set(event.value()),
                    }
                }
            }
            button {
                r#type: "button",
                class: "{PRIMARY_BUTTON} self-start",
                onclick: move |_| {
                    let songs = usize::try_from(*per_year.peek()).unwrap_or(10);
                    let years = (*start.peek(), *end.peek());
                    let id = year_by_year::start(starting.online(), years, songs, &genre.peek());
                    onopen.call(id);
                },
                "Start Challenge"
            }
            if !year_by_year::all(runtime.online()).is_empty() {
                section { class: GROUP,
                    for one in year_by_year::all(runtime.online()) {
                        button {
                            key: "{one.id}",
                            r#type: "button",
                            class: "{ROW} w-full text-start",
                            onclick: {
                                let id = one.id.clone();
                                move |_| onopen.call(id.clone())
                            },
                            span { class: ROW_TEXT,
                                span { "{one.title}" }
                                span { class: ROW_DETAIL, "Years: {one.winners.len()}/{one.total()}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One challenge: the year being picked, and every year's winner.
#[component]
fn Game(id: String, onclose: EventHandler<()>) -> Element {
    let runtime = use_runtime();
    let mut challenge = use_signal({
        let (runtime, id) = (runtime.clone(), id.clone());
        move || year_by_year::get(runtime.online(), &id).unwrap_or_default()
    });
    let mut year = use_signal(move || challenge.peek().next_year());
    let mut problem = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut deleting = use_signal(|| false);
    let reread = use_callback({
        let (runtime, id) = (runtime.clone(), id.clone());
        move |()| {
            let found = year_by_year::get(runtime.online(), &id).unwrap_or_default();
            challenge.set(found);
        }
    });
    // Runs a job that talks to YouTube, off the window's thread.
    let run = use_callback({
        let (runtime, id) = (runtime.clone(), id.clone());
        move |searching: Option<i32>| {
            if *busy.peek() {
                return;
            }
            busy.set(true);
            problem.set(String::new());
            let (online, id) = (runtime.online().clone(), id.clone());
            spawn(async move {
                let done = tokio::task::spawn_blocking(move || match searching {
                    Some(year) => year_by_year::search(&online, &id, year),
                    None => year_by_year::save_to_youtube(&online, &id),
                });
                match done.await {
                    Ok(Ok(())) => reread.call(()),
                    Ok(Err(failed)) => problem.set(format!("{failed:#}")),
                    Err(failed) => problem.set(failed.to_string()),
                }
                busy.set(false);
            });
        }
    });
    // The year shown gets its songs.
    use_effect(move || {
        if !busy()
            && let Some(shown) = year()
        {
            let had = challenge.peek().candidates.contains_key(&shown);
            if !had && problem.peek().is_empty() {
                run.call(Some(shown));
            }
        }
    });

    let now = challenge();
    let Challenge {
        title,
        winners,
        candidates,
        on_youtube,
        ..
    } = now.clone();
    let songs = year().and_then(|year| candidates.get(&year).cloned());
    let songs = songs.unwrap_or_default();
    let source = actions::source(&title, SourceKind::Playlist, Some(&now.playlist));
    let finished = now.next_year().is_none();
    let account = runtime.online().cookies().is_some();
    let [playing, picking, removing] = [(); 3].map(|()| runtime.clone());
    let listed = own_library::playlist(runtime.online(), &now.playlist);
    let playlist = listed.map(|list| list.songs).unwrap_or_default();
    let (whole, from, id_to_pick, id_to_delete) =
        (playlist.clone(), source.clone(), id.clone(), id);
    rsx! {
        PageHeader { title: "{title}" }
        div { class: COLUMN,
            div { class: "flex flex-wrap items-center gap-2",
                button {
                    r#type: "button",
                    class: SECONDARY_BUTTON,
                    onclick: move |_| onclose.call(()),
                    "All Challenges"
                }
                if !playlist.is_empty() {
                    button {
                        r#type: "button",
                        class: PRIMARY_BUTTON,
                        onclick: move |_| playing.play_list(whole.clone(), 0, from.clone()),
                        "Play Playlist"
                    }
                }
                span { class: "type-callout text-secondary",
                    "Years: {winners.len()}/{now.total()}"
                }
            }
            if finished {
                p { class: "type-callout text-secondary",
                    "Challenge complete. The playlist is in your library."
                }
                if on_youtube {
                    p { class: "type-callout text-secondary", "Saved to YouTube Music" }
                } else if account {
                    button {
                        r#type: "button",
                        class: "{SECONDARY_BUTTON} self-start",
                        disabled: busy(),
                        onclick: move |_| run.call(None),
                        "Save to YouTube Music"
                    }
                } else {
                    p { class: "type-callout text-secondary",
                        "Sign in to YouTube Music to save it there too."
                    }
                }
            }
            if !problem().is_empty() {
                p { class: "type-callout text-red", role: "alert", "{problem}" }
                if let Some(shown) = year() {
                    button {
                        r#type: "button",
                        class: "{SECONDARY_BUTTON} self-start",
                        onclick: move |_| run.call(Some(shown)),
                        "Try Again"
                    }
                }
            }
            if let Some(shown) = year() {
                h2 { class: "type-title-3-emphasized", "Choose your song of {shown}" }
                if busy() {
                    p { class: "type-callout text-secondary", role: "status", "Looking…" }
                }
                if !songs.is_empty() {
                    section { class: GROUP,
                        for (at, song) in songs.iter().cloned().enumerate() {
                            Candidate {
                                key: "{song.video_id}",
                                song: song.clone(),
                                chosen: winners.get(&shown).is_some_and(|w| w.video_id == song.video_id),
                                onplay: {
                                    let (runtime, songs, source) = (runtime.clone(), songs.clone(), source.clone());
                                    move |()| runtime.play_list(songs.clone(), at, source.clone())
                                },
                                onpick: {
                                    let (runtime, id) = (picking.clone(), id_to_pick.clone());
                                    move |()| {
                                        year_by_year::choose(runtime.online(), &id, shown, song.clone());
                                        reread.call(());
                                        let next = challenge.peek().next_year();
                                        problem.set(String::new());
                                        year.set(next);
                                    }
                                },
                            }
                        }
                    }
                }
            }
            section { class: GROUP,
                for each in now.start..=now.end {
                    button {
                        key: "{each}",
                        r#type: "button",
                        class: "{ROW} w-full gap-4 text-start disabled:opacity-50",
                        "aria-current": "{year() == Some(each)}",
                        // Years open in order; a picked one can be picked again.
                        disabled: !winners.contains_key(&each) && now.next_year() != Some(each),
                        onclick: move |_| {
                            problem.set(String::new());
                            year.set(Some(each));
                        },
                        span { class: "flex-none type-body-emphasized", "{each}" }
                        span { class: "min-w-0 flex-1 truncate type-body",
                            match winners.get(&each) {
                                Some(song) => format!("{} · {}", song.title, song.artist_line()),
                                None => "Not selected yet".to_owned(),
                            }
                        }
                    }
                }
            }
            button {
                r#type: "button",
                class: "{SECONDARY_BUTTON} self-start",
                onclick: move |_| deleting.set(true),
                "Delete Challenge"
            }
        }
        if deleting() {
            ConfirmDialog {
                title: "Delete this challenge?",
                description: if finished { "Its playlist stays." } else { "Its playlist goes too." },
                confirm: "Delete",
                onconfirm: move |()| {
                    year_by_year::delete(removing.online(), &id_to_delete);
                    onclose.call(());
                },
                oncancel: move |()| deleting.set(false),
            }
        }
    }
}

#[component]
fn Candidate(
    song: Track,
    chosen: bool,
    onplay: EventHandler<()>,
    onpick: EventHandler<()>,
) -> Element {
    rsx! {
        div { class: "{ROW} gap-3",
            button {
                r#type: "button",
                class: "{ROW_TEXT} text-start",
                title: "Play",
                onclick: move |_| onplay.call(()),
                span { class: "truncate", "{song.title}" }
                span { class: "{ROW_DETAIL} truncate", "{song.artist_line()}" }
            }
            button {
                r#type: "button",
                class: SECONDARY_BUTTON,
                disabled: chosen,
                "aria-label": "Pick {song.title}",
                onclick: move |_| onpick.call(()),
                if chosen { "Picked" } else { "Pick" }
            }
        }
    }
}
