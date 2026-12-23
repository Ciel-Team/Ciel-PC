//! A picture of your listening to save or copy: one image, or the whole story as a GIF.

use anyhow::{Context, Result};
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::{Local, TimeZone};
use ciel_core::replay::{Period, Row, Summary, thousands};
use dioxus::prelude::*;
use image::{
    Delay, Frame,
    codecs::gif::{GifEncoder, Repeat},
    imageops::FilterType,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{cards, cards::StoryPage, listening, poster::DRAW, story::use_artist_art};
use crate::i18n::{fill, tr};
use crate::{
    actions::copy_image,
    pages::{party::NICKNAME, settings::kit::Pills},
    state::use_runtime,
    ui::{
        dialog::{Dialog, DialogButton},
        toast::use_toasts,
    },
};

/// How long the GIF holds each page, in milliseconds: long enough to read.
const HOLD: u32 = 2500;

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
        "title": fill("Wrapped · {label}", &[("label", &label)]),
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

/// The picture's file, PNG or GIF.
fn bytes(poster: &Poster) -> Result<Vec<u8>> {
    let (_, data) = poster.url.split_once(',').context("the picture is empty")?;
    Ok(STANDARD.decode(data)?)
}

fn copy(poster: &Poster) -> Result<()> {
    let picture = image::load_from_memory(&bytes(poster)?)?.into_rgba8();
    copy_image(picture.width(), picture.height(), picture.into_raw())
}

/// The pages one after another, looping. Two thirds of their size keeps the file small
/// enough to send.
fn looping(pages: &[Vec<u8>]) -> Result<Vec<u8>> {
    let mut made = Vec::new();
    let mut encoder = GifEncoder::new_with_speed(&mut made, 10);
    encoder.set_repeat(Repeat::Infinite)?;
    for page in pages {
        let page = image::load_from_memory(page)?;
        let (width, height) = (page.width() * 2 / 3, page.height() * 2 / 3);
        let page = page.resize_exact(width, height, FilterType::Triangle);
        let held = Delay::from_numer_denom_ms(HOLD, 1);
        encoder.encode_frame(Frame::from_parts(page.into_rgba8(), 0, 0, held))?;
    }
    drop(encoder);
    Ok(made)
}

async fn draw(data: Value) -> Result<Poster> {
    let drawing = document::eval(DRAW);
    drawing.send(data)?;
    Ok(drawing.join::<Poster>().await?)
}

/// Draws one page, or every page into a GIF.
async fn make(pages: Vec<Value>, moving: bool) -> Result<Poster> {
    let mut drawn = Vec::new();
    for page in pages {
        drawn.push(draw(page).await?);
    }
    if !moving {
        return drawn.pop().context("nothing to draw");
    }
    let wide = drawn.first().is_some_and(|page| page.wide);
    let pictures = drawn.iter().map(bytes).collect::<Result<Vec<_>>>()?;
    let made = tokio::task::spawn_blocking(move || looping(&pictures)).await??;
    let url = format!("data:image/gif;base64,{}", STANDARD.encode(made));
    Ok(Poster { url, wide })
}

async fn save(poster: Poster) -> Result<bool> {
    let kind = match poster.url.starts_with("data:image/gif") {
        true => "gif",
        false => "png",
    };
    let chosen = rfd::AsyncFileDialog::new()
        .set_file_name(format!("ciel-wrapped.{kind}"))
        .add_filter(kind.to_uppercase(), &[kind])
        .save_file()
        .await;
    let Some(file) = chosen else {
        return Ok(false);
    };
    std::fs::write(file.path(), bytes(&poster)?)?;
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
    let mut moving = use_signal(|| false);
    let gif = moving();
    // Drawn again when the artists' portraits arrive.
    let data: Vec<Value> = if gif {
        let story = cards::pages(&shown).into_iter();
        story
            .map(|page| words(&shown, period, Some(page), &holder, &since))
            .collect()
    } else {
        vec![words(&shown, period, page, &holder, &since)]
    };
    let mut poster = use_signal(|| None::<Result<Poster, ()>>);
    // A slow GIF must not land on top of the image chosen after it.
    let mut latest = use_signal(|| 0_u32);
    use_effect(use_reactive!(|data, gif| {
        poster.set(None);
        let turn = *latest.peek() + 1;
        latest.set(turn);
        let pages = data.clone();
        spawn(async move {
            let made = make(pages, gif).await;
            if *latest.peek() == turn {
                poster.set(Some(
                    made.map_err(|problem| eprintln!("replay: {problem:#}")),
                ));
            }
        });
    }));
    let ready = poster().and_then(Result::ok);
    let (saving, sharing) = (ready.clone(), ready.clone());
    rsx! {
        Dialog {
            title: tr("Share Wrapped"),
            description: if page.is_some() { tr("Share this moment from your Wrapped.") } else { tr("Share a picture of your listening highlights.") },
            onclose,
            actions: rsx! {
                DialogButton { onclick: onclose, {tr("Close")} }
                DialogButton { primary: gif, disabled: ready.is_none(),
                    onclick: move |()| {
                        let Some(poster) = saving.clone() else { return };
                        spawn(async move {
                            if let Err(problem) = save(poster).await {
                                eprintln!("replay: {problem:#}");
                                toasts.say(tr("Couldn’t save the picture"));
                            }
                        });
                    },
                    if gif { {tr("Save GIF")} } else { {tr("Save image")} }
                }
                // The clipboard holds still pictures only.
                if !gif {
                    DialogButton { primary: true, disabled: ready.is_none(),
                        onclick: move |()| {
                            let Some(poster) = &sharing else { return };
                            match copy(poster) {
                                Ok(()) => toasts.say(tr("Wrapped image copied")),
                                Err(problem) => {
                                    eprintln!("replay: {problem:#}");
                                    toasts.say(tr("Couldn’t share the image"));
                                }
                            }
                        },
                        {tr("Share")}
                    }
                }
            },
            div { class: "mb-3 flex justify-center",
                Pills {
                    label: "Format",
                    value: if gif { "gif" } else { "image" },
                    options: &[("image", "Image"), ("gif", "GIF of every page")],
                    onchange: move |to: &'static str| moving.set(to == "gif"),
                }
            }
            div { class: "grid min-h-[180px] place-items-center",
                match poster() {
                    Some(Ok(poster)) => rsx! {
                        img { src: "{poster.url}", alt: tr("Wrapped image preview"),
                            class: "max-h-[min(42dvh,320px)] rounded-[16px] shadow-glass",
                            class: if poster.wide { "aspect-[16/9] w-full" } else { "aspect-[9/16]" },
                        }
                    },
                    drawn => rsx! {
                        p { role: "status", class: "text-secondary",
                            if drawn.is_some() {
                                {tr("Couldn’t create the picture.")}
                            } else if gif {
                                {tr("Making the GIF…")}
                            } else {
                                {tr("Preparing image…")}
                            }
                        }
                    },
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use image::{AnimationDecoder, ImageFormat, Rgba, RgbaImage, codecs::gif::GifDecoder};

    use super::*;

    #[test]
    fn every_page_is_a_frame_of_one_gif() {
        let page = |shade| {
            let mut png = Cursor::new(Vec::new());
            let picture = RgbaImage::from_pixel(6, 9, Rgba([shade, 0, 0, 255]));
            picture.write_to(&mut png, ImageFormat::Png).unwrap();
            png.into_inner()
        };
        let made = looping(&[page(10), page(200)]).unwrap();
        let frames = GifDecoder::new(Cursor::new(made)).unwrap().into_frames();
        let frames = frames.collect_frames().unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].buffer().dimensions(), (4, 6));
    }
}
