//! The Replay story, as in 2.x and on the phone: the whole window, a page at a time, each
//! with a moment of a song under it, and a picture of any page to share.

mod backdrop;
mod pages;
mod sound;

use std::{cell::RefCell, rc::Rc, thread};

use anyhow::{Context, Result};
use chrono::Local;
use ciel_core::{
    choices::{IN_PARTY, on},
    replay::{self, Row, Summary, listening, thousands},
};
use serde_json::Value;
use slint::{ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};

use super::{Screen, replay::period, tell};
use crate::{
    App, Music, Replay, ReplayCards, Story, StoryArt, StoryFact, StoryPage, StoryRow, Toast,
};
use sound::{Clips, Heard};

const SOUND: &str = "replay-sound";
const SHOWN: usize = 5;

struct State {
    summary: Summary,
    kinds: Vec<&'static str>,
    clips: Clips,
    // The song playing when the story began, paused for its sound and resumed after.
    paused_song: bool,
    poster: Option<SharedPixelBuffer<Rgba8Pixel>>,
}

type Shared = Rc<RefCell<State>>;

fn plays(n: u32) -> String {
    format!(
        "{} {}",
        thousands(u64::from(n)),
        if n == 1 { "play" } else { "plays" }
    )
}

fn rows(rows: &[Row]) -> ModelRc<StoryRow> {
    let made = rows.iter().take(SHOWN).map(|row| StoryRow {
        title: row.title.as_str().into(),
        subtitle: row.subtitle.clone().unwrap_or_default().into(),
        art: row.artwork.clone().unwrap_or_default().into(),
        time: listening(row.ms).into(),
        plays: plays(row.plays).into(),
    });
    ModelRc::new(VecModel::from(made.collect::<Vec<_>>()))
}

fn facts(facts: Vec<(String, String)>, value_first: bool) -> ModelRc<StoryFact> {
    let made = facts.into_iter().map(|(a, b)| {
        let (value, label) = if value_first { (a, b) } else { (b, a) };
        StoryFact {
            value: value.into(),
            label: label.into(),
        }
    });
    ModelRc::new(VecModel::from(made.collect::<Vec<_>>()))
}

/// Markdown's marks in a run of words, kept as words.
fn plain(text: &str) -> String {
    text.chars().fold(String::new(), |mut out, c| {
        if "\\`*_[]<>#!~&".contains(c) {
            out.push('\\');
        }
        out.push(c);
        out
    })
}

/// The heading: dim around a bright, bold middle, as 2.x's `Headline`.
fn heading(before: &str, focus: &str, after: &str) -> slint::StyledText {
    let text = format!(
        "{}<font color=\"white\">**{}**</font>{}",
        plain(before),
        plain(focus),
        plain(after)
    );
    slint::StyledText::from_markdown(&text).unwrap_or_default()
}

/// The page's artwork, as 2.x's `storyArtwork` picks it.
fn art_of(s: &Summary, page: &str) -> Option<String> {
    let pinned = match page {
        "songs" => s.songs.first(),
        "artists" => s.artists.first(),
        "albums" => s.albums.first(),
        _ => None,
    };
    if let Some(art) = pinned.and_then(|row| row.artwork.clone()) {
        return Some(art);
    }
    let mut pool: Vec<String> = Vec::new();
    for row in s.songs.iter().chain(&s.artists).chain(&s.albums) {
        if let Some(art) = row.artwork.as_ref().filter(|art| !pool.contains(art)) {
            pool.push(art.clone());
        }
    }
    let order = [
        "intro", "minutes", "artists", "songs", "albums", "genres", "habits", "summary",
    ];
    let at = order.iter().position(|p| *p == page).unwrap_or(0);
    (!pool.is_empty()).then(|| pool[at % pool.len()].clone())
}

fn open(screen: &Screen, state: &Shared, start: &str) {
    let app = screen.window.unwrap();
    let chosen = period(&app.global::<Replay>().get_period());
    let summary = replay::summarize(&screen.replay.kept().sessions, chosen, Local::now());
    let label = chosen.label(Local::now());
    let week = matches!(chosen, replay::Period::Week);
    let kinds = pages::pages(&summary);
    let story = app.global::<Story>();
    let fallback = backdrop::fallback();
    let made: Vec<StoryPage> = kinds
        .iter()
        .map(|kind| {
            let [before, focus, after] = pages::headline(&summary, kind, &label, week);
            StoryPage {
                kind: (*kind).into(),
                heading: heading(&before, &focus, &after),
                note: pages::note(&summary, kind).into(),
                backdrop: backdrop::paint(&fallback, pages::hue(kind)),
            }
        })
        .collect();
    let model = Rc::new(VecModel::from(made));
    story.set_pages(ModelRc::from(model.clone()));
    story.set_label(format!("Replay · {label}").into());
    let collage = pages::collage(&summary)
        .into_iter()
        .map(|(art, round)| StoryArt {
            art: art.into(),
            round,
        });
    story.set_collage(ModelRc::new(VecModel::from(collage.collect::<Vec<_>>())));
    story.set_songs(rows(&summary.songs));
    story.set_artists(rows(&summary.artists));
    story.set_albums(rows(&summary.albums));
    story.set_habits(facts(pages::habits(&summary), true));
    story.set_recap(facts(pages::recap(&summary), false));
    let sound = screen.online.store().extension.get(SOUND) != Some(&Value::from("off"));
    story.set_sound(sound);
    story.set_paused(false);
    story.set_progress(0.0);
    story.set_heard("".into());
    story.set_sharing(false);
    // Each page's own colours, as its artwork comes in.
    let arts: Vec<(usize, Option<String>, f32)> = kinds
        .iter()
        .enumerate()
        .map(|(at, kind)| (at, art_of(&summary, kind), pages::hue(kind)))
        .collect();
    let window = screen.window.clone();
    thread::spawn(move || {
        for (at, art, hue) in arts {
            let Some(picture) = art.and_then(|art| backdrop::picture(&art)) else {
                continue;
            };
            let palette = backdrop::palette(&picture);
            let _ = window.upgrade_in_event_loop(move |app| {
                let pages = app.global::<Story>().get_pages();
                if let Some(mut page) = pages.row_data(at) {
                    page.backdrop = backdrop::paint(&palette, hue);
                    pages.set_row_data(at, page);
                }
            });
        }
    });
    let at = kinds.iter().position(|kind| *kind == start).unwrap_or(0);
    let mut held = state.borrow_mut();
    held.summary = summary;
    held.kinds = kinds;
    drop(held);
    story.set_at(at as i32);
}

/// Plays the page's moment of song, or nothing when the sound is off or in a party.
fn shown(screen: &Screen, state: &Shared, at: usize) {
    let app = screen.window.unwrap();
    let story = app.global::<Story>();
    let mut held = state.borrow_mut();
    let kind = held.kinds.get(at).copied().unwrap_or("intro");
    let clip = pages::clip(&held.summary, kind).cloned();
    let Some(clip) = clip.filter(|_| story.get_sound() && !on(&IN_PARTY)) else {
        held.clips.stop();
        story.set_heard("".into());
        return;
    };
    let now = app.global::<Music>().get_now();
    if now.playing {
        held.paused_song = true;
        screen.player.set_playing(false);
    }
    let volume = if now.muted { 0.0 } else { now.volume * 0.75 };
    let start = pages::clip_start(clip.duration_sec, kind);
    let window = screen.window.clone();
    held.clips.play(clip.video_id, start, volume, move |heard| {
        let _ = window.upgrade_in_event_loop(move |app| {
            let said = match heard {
                Heard::Loading => "loading",
                Heard::Playing => "",
                Heard::Failed => "failed",
            };
            app.global::<Story>().set_heard(said.into());
        });
    });
}

fn close(screen: &Screen, state: &Shared) {
    let app = screen.window.unwrap();
    let mut held = state.borrow_mut();
    held.clips.stop();
    held.poster = None;
    if std::mem::take(&mut held.paused_song) && !on(&IN_PARTY) {
        screen.player.set_playing(true);
    }
    let story = app.global::<Story>();
    story.set_sharing(false);
    story.set_at(-1);
}

/// A picture of the page as it is, without its buttons.
fn take(app: &App) -> Result<SharedPixelBuffer<Rgba8Pixel>> {
    let story = app.global::<Story>();
    story.set_posing(true);
    let shot = app.window().take_snapshot();
    story.set_posing(false);
    Ok(shot?)
}

/// The page's picture as a PNG, for a Mac's clipboard.
#[cfg_attr(windows, allow(dead_code))]
fn png(shot: &SharedPixelBuffer<Rgba8Pixel>) -> Result<Vec<u8>> {
    let picture = image::RgbaImage::from_raw(shot.width(), shot.height(), shot.as_bytes().to_vec())
        .context("the story's picture")?;
    let mut png = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut png, image::ImageFormat::Png)?;
    Ok(png.into_inner())
}

fn save(shot: &SharedPixelBuffer<Rgba8Pixel>, label: &str) -> Result<()> {
    let picture = image::RgbaImage::from_raw(shot.width(), shot.height(), shot.as_bytes().to_vec())
        .context("the story's picture")?;
    let folder = dirs::picture_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Ciel");
    std::fs::create_dir_all(&folder)?;
    let file = folder.join(format!(
        "Ciel Replay – {}.png",
        label.trim_start_matches("Replay · ")
    ));
    picture.save(&file)?;
    let _ = ciel_platform::open::reveal(&file);
    Ok(())
}

pub(super) fn join(app: &App, screen: &Screen) {
    let state: Shared = Rc::new(RefCell::new(State {
        summary: Summary::default(),
        kinds: Vec::new(),
        clips: Clips::new(screen.online.clone()),
        paused_song: false,
        poster: None,
    }));
    let story = app.global::<Story>();
    let (on_, held) = (screen.clone(), state.clone());
    story.on_open(move |start| open(&on_, &held, &start));
    let (on_, held) = (screen.clone(), state.clone());
    app.global::<ReplayCards>().on_open(move |page| {
        let start = pages::ALL.get(page as usize).copied().unwrap_or("intro");
        on_.window
            .unwrap()
            .global::<Replay>()
            .set_period("all".into());
        open(&on_, &held, start);
    });
    let (on_, held) = (screen.clone(), state.clone());
    story.on_shown(move |at| shown(&on_, &held, at as usize));
    let (on_, held) = (screen.clone(), state.clone());
    story.on_retry_sound(move || {
        let at = on_.window.unwrap().global::<Story>().get_at();
        shown(&on_, &held, at as usize);
    });
    let (on_, held) = (screen.clone(), state.clone());
    story.on_set_sound(move |sound| {
        let app = on_.window.unwrap();
        let story = app.global::<Story>();
        story.set_sound(sound);
        let mut store = on_.online.store();
        store
            .extension
            .set(SOUND, Value::from(if sound { "on" } else { "off" }));
        let _ = store.extension.save();
        drop(store);
        shown(&on_, &held, story.get_at() as usize);
    });
    let (window, held) = (app.as_weak(), state.clone());
    story.on_set_paused(move |paused| {
        window.unwrap().global::<Story>().set_paused(paused);
        held.borrow().clips.pause(paused);
    });
    let (on_, held) = (screen.clone(), state.clone());
    story.on_close(move || close(&on_, &held));
    let (window, held) = (app.as_weak(), state.clone());
    story.on_share(move || {
        let app = window.unwrap();
        match take(&app) {
            Ok(shot) => {
                let story = app.global::<Story>();
                story.set_poster(Image::from_rgba8(shot.clone()));
                held.borrow().clips.pause(true);
                held.borrow_mut().poster = Some(shot);
                story.set_sharing(true);
            }
            Err(problem) => tell(&app, Err(problem)),
        }
    });
    let (window, held) = (app.as_weak(), state.clone());
    story.on_unshare(move || {
        let app = window.unwrap();
        let story = app.global::<Story>();
        story.set_sharing(false);
        held.borrow().clips.pause(story.get_paused());
    });
    let (window, held) = (app.as_weak(), state.clone());
    story.on_save_poster(move || {
        let app = window.unwrap();
        let Some(shot) = held.borrow().poster.clone() else {
            return;
        };
        match save(&shot, &app.global::<Story>().get_label()) {
            Ok(()) => app
                .global::<Toast>()
                .invoke_say("Saved in Pictures › Ciel.".into()),
            Err(problem) => tell(&app, Err(problem)),
        }
    });
    let (window, held) = (app.as_weak(), state);
    story.on_copy_poster(move || {
        let app = window.unwrap();
        let Some(shot) = held.borrow().poster.clone() else {
            return;
        };
        #[cfg(windows)]
        let copied =
            ciel_platform::clipboard::copy_image(shot.width(), shot.height(), shot.as_bytes());
        #[cfg(not(windows))]
        let copied = png(&shot).and_then(|png| ciel_platform::mac::copy_png(&png));
        match copied {
            Ok(()) => app
                .global::<Toast>()
                .invoke_say("Replay image copied".into()),
            Err(_) => app
                .global::<Toast>()
                .invoke_say("Couldn’t share the image".into()),
        }
    });
}

/// The story belongs to the window it opened over: leaving the page closes it.
pub(super) fn leave(screen: &Screen) {
    let app = screen.window.unwrap();
    if app.global::<Story>().get_at() >= 0 {
        app.global::<Story>().invoke_close();
    }
}
