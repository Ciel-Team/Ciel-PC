//! The pill on the cover that jumps to the song's best part, as on the phone.

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError},
};

use ciel_core::{
    lyrics::{Finder, Query},
    model::Track,
};
use ciel_runtime::player::local;
use dioxus::prelude::*;

use crate::{
    i18n::tr,
    icons::Icon,
    panel::LyricsChoices,
    state::{Heard, use_runtime},
};

/// Starts already found, in seconds, so reopening the player doesn't ask again.
static FOUND: LazyLock<Mutex<HashMap<String, f64>>> = LazyLock::new(Mutex::default);
fn found_before() -> MutexGuard<'static, HashMap<String, f64>> {
    FOUND.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Playing this far past the start counts as having heard it.
const HEARD: f64 = 20.0;

#[component]
pub(super) fn BestPart(track: Track) -> Element {
    let runtime = use_runtime();
    let finder = use_context::<Arc<Finder>>();
    let heard = use_context::<Heard>();
    let LyricsChoices(choices) = use_context();
    let found = use_resource({
        let runtime = runtime.clone();
        move || {
            let (track, online) = (track.clone(), runtime.online().clone());
            let (finder, settings) = (finder.clone(), choices.peek().clone());
            let duration = i64::from(heard.now.peek().duration) * 1000;
            async move {
                let id = track.video_id.clone();
                let known = found_before().get(&id).copied();
                if known.is_some() {
                    return known;
                }
                let asked = tokio::task::spawn_blocking(move || {
                    let youtube = online.youtube().ok()?;
                    let lines = finder.find(
                        Some(&youtube),
                        Query::new(&track),
                        settings.enabled(),
                        settings.prefer_syllables,
                        Arc::new(|_, _| {}),
                    );
                    let lines = lines.filter(|found| found.timed());
                    let lines = lines.map(|found| found.lines).unwrap_or_default();
                    let video = local::is_youtube(&track.video_id).then_some(&*track.video_id);
                    youtube.best_part(video, duration, &lines)
                });
                let at = asked.await.ok().flatten()? as f64 / 1000.0;
                found_before().insert(id, at);
                Some(at)
            }
        }
    });
    // Once reached, seeking back doesn't bring the button again.
    let mut passed = use_signal(|| false);
    use_effect(move || {
        let position = f64::from(heard.now.read().position);
        if let Some(Some(at)) = *found.read()
            && (at..=at + HEARD).contains(&position)
            && !*passed.peek()
        {
            passed.set(true);
        }
    });
    let Some(Some(at)) = found() else {
        return rsx! {};
    };
    let now = heard.now.read();
    let ahead = f64::from(now.position) < at && !passed() && !now.mixing;
    rsx! {
        div { class: "pointer-events-none absolute inset-x-0 bottom-3 z-1 flex animate-fade-in justify-center",
            button { r#type: "button",
                class: "ciel-best-part pointer-events-auto flex items-center gap-1.5 rounded-pill bg-black/60 px-3 py-1.5 type-callout-medium text-white transition-opacity duration-300 ease-in-out disabled:pointer-events-none disabled:opacity-0",
                disabled: !ahead,
                "aria-label": tr("Jump to the best part"),
                onclick: move |_| {
                    passed.set(true);
                    runtime.player().seek(at);
                },
                Icon { name: "MusicNote", size: 15 }
                {tr("Best part")}
            }
        }
    }
}
