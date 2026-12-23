//! A picture of your listening to save or copy.

use anyhow::{Context, Result};
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::{Local, TimeZone};
use ciel_core::replay::{Period, Row, Summary, thousands};
use dioxus::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{cards, cards::StoryPage, listening, poster::DRAW, story::use_artist_art};
use crate::i18n::{fill, tr};
use crate::{
    actions::copy_image,
    pages::party::NICKNAME,
    state::use_runtime,
    ui::{
        dialog::{Dialog, DialogButton},
        toast::use_toasts,
    },
};

#[derive(Clone, Deserialize)]
struct Poster {
    url: String,
    wide: bool,
}

fn rows(rows: &[Row], shown: usize) -> Value {
    let rows = rows.iter().take(shown).map(|row| {
        json!({
            "title": row.title,
            "subtitle": row.subtitle,
            "artwork": row.artwork,
            "time": listening(row.ms),
        })
    });
    rows.collect()
}

/// Everything the drawing needs, already worded.
fn words(s: &Summary, period: Period, page: Option<StoryPage>, holder: &str, since: &str) -> Value {
    let label = period.label(Local::now());
    let lead = match page {
        Some(page) => cards::art_of(s, page),
        None => s.songs.first().and_then(|row| row.artwork.clone()),
    };
    let day = s
        .busiest_day
        .and_then(|at| Local.timestamp_millis_opt(at).single())
        .map_or_else(|| "—".into(), |day| day.format("%-m/%-d/%Y").to_string());
    let peak = s
        .peak_hour
        .map_or_else(|| "—".into(), |h| format!("{h}:00"));
    let top = |rows: &[Row]| rows.first().map_or("—", |row| &row.title).to_owned();
    let minutes = s.total_ms / 60_000;
    let since = match since {
        "" => String::new(),
        since => format!(
            " · {}",
            fill("Listening since {since}", &[("since", &since)])
        ),
    };
    json!({
        "page": page,
        "title": fill("Replay · {label}", &[("label", &label)]),
        "holder": format!("{holder}{since}"),
        "lead": lead,
        "hue": page.map_or(0.0, cards::hue),
        "minutes": thousands(minutes),
        "counts": fill("{plays} plays · {songs} songs · {artists} artists", &[("plays", &s.plays), ("songs", &s.songs.len()), ("artists", &s.artists.len())]),
        "headline": page.map(|page| cards::headline(s, page, &label, period == Period::Week)),
        "songs": rows(&s.songs, 5),
        "artists": rows(&s.artists, 5),
        "albums": rows(&s.albums, 3),
        "shape": [
            [tr("Songs"), s.songs.len().to_string()],
            [tr("Artists"), s.artists.len().to_string()],
            [tr("Albums"), s.albums.len().to_string()],
            [tr("Peak hour"), peak],
            [tr("Busiest day"), day],
        ],
        "facts": if page == Some("habits") {
            json!([[tr("Different albums"), s.albums.len().to_string()], [tr("Busiest day"), day], [tr("Your listening hours"), peak]])
        } else {
            json!([[tr("Minutes"), minutes.to_string()], [tr("Top song"), top(&s.songs)], [tr("Top artist"), top(&s.artists)], [tr("Top album"), top(&s.albums)]])
        },
    })
}

fn png(poster: &Poster) -> Result<Vec<u8>> {
    let (_, data) = poster.url.split_once(',').context("the picture is empty")?;
    Ok(STANDARD.decode(data)?)
}

fn copy(poster: &Poster) -> Result<()> {
    let picture = image::load_from_memory(&png(poster)?)?.into_rgba8();
    copy_image(picture.width(), picture.height(), picture.into_raw())
}

async fn save(poster: Poster) -> Result<bool> {
    let chosen = rfd::AsyncFileDialog::new()
        .set_file_name("ciel-replay.png")
        .add_filter("PNG", &["png"])
        .save_file()
        .await;
    let Some(file) = chosen else {
        return Ok(false);
    };
    std::fs::write(file.path(), png(&poster)?)?;
    Ok(true)
}

#[component]
pub fn Share(
    summary: Summary,
    period: Period,
    page: Option<StoryPage>,
    onclose: EventHandler<()>,
) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let shown = use_artist_art(&summary);
    let holder = use_hook(|| {
        let store = runtime.online().store();
        let name = store.settings.get(NICKNAME).and_then(Value::as_str);
        match name.map(str::trim) {
            Some(name) if !name.is_empty() => name.to_owned(),
            _ => tr("Ciel Listener").to_owned(),
        }
    });
    let since = use_hook(|| {
        let since = runtime.replay().since();
        since
            .and_then(|at| Local.timestamp_millis_opt(at).single())
            .map(|date| date.format("%m/%y").to_string())
            .unwrap_or_default()
    });
    // Drawn again when the artists' portraits arrive.
    let data = words(&shown, period, page, &holder, &since);
    let mut poster = use_signal(|| None::<Result<Poster, ()>>);
    use_effect(use_reactive!(|data| {
        poster.set(None);
        let drawing = document::eval(DRAW);
        let sent = drawing.send(data);
        spawn(async move {
            let drawn = match sent {
                Ok(()) => drawing.join::<Poster>().await.map_err(drop),
                Err(_) => Err(()),
            };
            poster.set(Some(drawn));
        });
    }));
    let ready = poster().and_then(Result::ok);
    let (saving, sharing) = (ready.clone(), ready.clone());
    rsx! {
        Dialog {
            title: tr("Share Replay"),
            description: if page.is_some() { tr("Share this moment from your Replay.") } else { tr("Share a picture of your listening highlights.") },
            onclose,
            actions: rsx! {
                DialogButton { onclick: onclose, {tr("Close")} }
                DialogButton { disabled: ready.is_none(),
                    onclick: move |()| {
                        let Some(poster) = saving.clone() else { return };
                        spawn(async move {
                            if let Err(problem) = save(poster).await {
                                eprintln!("replay: {problem:#}");
                                toasts.say(tr("Couldn’t save the image"));
                            }
                        });
                    },
                    {tr("Save image")}
                }
                DialogButton { primary: true, disabled: ready.is_none(),
                    onclick: move |()| {
                        let Some(poster) = &sharing else { return };
                        match copy(poster) {
                            Ok(()) => toasts.say(tr("Replay image copied")),
                            Err(problem) => {
                                eprintln!("replay: {problem:#}");
                                toasts.say(tr("Couldn’t share the image"));
                            }
                        }
                    },
                    {tr("Share")}
                }
            },
            div { class: "grid min-h-[180px] place-items-center",
                match poster() {
                    Some(Ok(poster)) => rsx! {
                        img { src: "{poster.url}", alt: tr("Replay image preview"),
                            class: "max-h-[min(42dvh,320px)] rounded-[16px] shadow-glass",
                            class: if poster.wide { "aspect-[16/9] w-full" } else { "aspect-[9/16]" },
                        }
                    },
                    drawn => rsx! {
                        p { role: "status", class: "text-secondary",
                            if drawn.is_some() { {tr("Couldn’t create the image.")} } else { {tr("Preparing image…")} }
                        }
                    },
                }
            }
        }
    }
}
