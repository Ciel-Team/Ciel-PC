//! The Replay story: full window, one page at a time, each with a short song clip.

mod controls;
mod sound;

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use ciel_core::{
    choices::{IN_PARTY, on},
    pictures::sized,
    replay::{Period, Summary},
};
use ciel_runtime::replay::Heard;
use dioxus::prelude::*;
use serde_json::Value;

use self::{
    controls::{Bars, Bottom, SOUND, Top},
    sound::use_sound,
};
use super::{backdrop, cards, cards::StoryPage, content::Content, share::Share};
use crate::i18n::{fill, tr};
use crate::{
    load::{Load, use_page},
    state::use_runtime,
};

const PAGE: Duration = Duration::from_secs(14);

/// Top artists shown with their own portraits instead of a cover.
pub fn use_artist_art(summary: &Summary) -> Summary {
    let wanted: Vec<(String, String, Option<String>)> = summary
        .artists
        .iter()
        .take(5)
        .map(|row| {
            (
                row.key.clone(),
                row.title.clone(),
                row.track.artist_id.clone(),
            )
        })
        .collect();
    let names: Vec<&str> = wanted.iter().map(|w| w.0.as_str()).collect();
    let (found, _) = use_page(format!("replay-art:{}", names.join("|")), move |online| {
        let youtube = online.youtube()?;
        let art = wanted.iter().map(|(key, name, id)| {
            let art = match id {
                Some(id) => youtube.artist(id).ok().and_then(|page| page.hero_image),
                None => youtube.search(name).ok().and_then(|found| {
                    let same = |title: &str| title.trim().to_lowercase() == *key;
                    let mut artists = found.artists.into_iter();
                    artists.find(|a| same(&a.title)).and_then(|a| a.thumbnail)
                }),
            };
            (key.clone(), art)
        });
        Ok(art.collect::<HashMap<_, _>>())
    });
    let mut shown = summary.clone();
    for row in &mut shown.artists {
        row.artwork = match &found {
            Load::Ready(art) => art.get(&row.key).cloned().flatten(),
            _ => None,
        };
    }
    shown
}

#[component]
pub fn Story(
    summary: Summary,
    period: Period,
    start: StoryPage,
    onclose: EventHandler<()>,
) -> Element {
    let runtime = use_runtime();
    let pages = use_hook(|| cards::pages(&summary));
    let count = pages.len();
    let mut at = use_signal(|| pages.iter().position(|p| *p == start).unwrap_or(0));
    let mut progress = use_signal(|| 0.0_f64);
    let paused = use_signal(|| false);
    let mut sharing = use_signal(|| false);
    let sound = use_signal(move || {
        let store = runtime.online().store();
        store.extension.get(SOUND) != Some(&Value::from("off"))
    });
    let page = pages[at().min(count - 1)];
    let shown = use_artist_art(&summary);
    let step = use_callback(move |forward: bool| {
        let next = match forward {
            true => (*at.peek() + 1).min(count - 1),
            false => at.peek().saturating_sub(1),
        };
        at.set(next);
        progress.set(0.0);
    });
    let playing = use_sound(&summary, pages, at, sound, paused, sharing);
    // Each page stays its time, then the next comes; after the last, the story closes.
    use_future(move || async move {
        let mut last = Instant::now();
        loop {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let passed = last.elapsed();
            last = Instant::now();
            if *paused.peek() || *sharing.peek() || *playing.heard.peek() == Some(Heard::Loading) {
                continue;
            }
            let done = *progress.peek() + passed.as_secs_f64() / PAGE.as_secs_f64();
            if done < 1.0 {
                progress.set(done);
            } else if *at.peek() < count - 1 {
                step.call(true);
            } else {
                onclose.call(());
            }
        }
    });
    let background = use_background(cards::art_of(&shown, page), page);
    let label = period.label(chrono::Local::now());
    rsx! {
        div { class: "replay-story-overlay fixed inset-0 z-(--z-modal) grid size-full place-items-center overflow-hidden bg-black p-0",
            // Drawn above the sidebar and the player.
            "data-modal": "true",
            div {
                role: "dialog", "aria-modal": "true", "aria-label": tr("Wrapped story"), tabindex: "-1",
                class: "replay-story-frame relative flex size-full flex-col overflow-hidden bg-[#17171a] px-5 pb-[18px] text-white outline-none",
                // It has to be on the page and raised before it can take focus.
                onmounted: move |event| async move {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    let _ = event.set_focus(true).await;
                },
                // shortcut: no hold or swipe; the web app has them only for touch and
                // narrow windows.
                onkeydown: move |event: KeyboardEvent| {
                    event.stop_propagation();
                    match event.key() {
                        Key::Named(NamedKey::Escape) => onclose.call(()),
                        Key::Named(NamedKey::ArrowRight) => step.call(true),
                        Key::Named(NamedKey::ArrowLeft) => step.call(false),
                        _ => {}
                    }
                },
                div { "aria-hidden": "true", class: "pointer-events-none absolute inset-0", style: "background: {background}" }
                Top { sound, paused, onclose }
                Bars { at: at(), count, progress: progress() }
                div { class: "relative mt-[14px] flex items-center gap-2 font-bold",
                    span { class: "flex-1", {fill("Wrapped · {label}", &[("label", &label)])} }
                    span { "aria-hidden": "true", class: "replay-card-logo h-[17px] w-[26px]" }
                    " Ciel"
                }
                div { key: "{page}", class: "replay-story-body relative mt-5 flex min-h-0 flex-1 flex-col",
                    Content { summary: shown, period, page }
                }
                Bottom { at: at(), count, audible: sound() && !on(&IN_PARTY), playing, step, sharing, onclose }
            }
        }
        if sharing() {
            Share { summary: summary.clone(), period, page, onclose: move |()| sharing.set(false) }
        }
    }
}

/// The page's colours, from its artwork.
fn use_background(art: Option<String>, page: StoryPage) -> String {
    let mut colours = use_signal(backdrop::fallback);
    use_effect(use_reactive!(|art| {
        colours.set(backdrop::fallback());
        let Some(art) = art else { return };
        spawn(async move {
            let found = tokio::task::spawn_blocking(move || {
                backdrop::picture(&sized(&art, 128)).map(|picture| backdrop::palette(&picture))
            });
            if let Ok(Some(found)) = found.await {
                colours.set(found);
            }
        });
    }));
    backdrop::css(&colours(), cards::hue(page))
}
