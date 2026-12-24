//! The season's snow on Home, and the music behind the sidebar's logo.

use std::sync::Arc;

use ciel_core::{christmas, player::SourceKind};
use ciel_runtime::Runtime;
use dioxus::prelude::*;

use crate::i18n::tr;
use crate::{
    actions,
    look::Looks,
    state::use_runtime,
    ui::{moods, toast::Toasts},
};

const FLAKES: u32 = 60;

pub fn is_on() -> bool {
    christmas::is_on(moods::now())
}

/// A light fall of snow. CSS moves it, and it takes no clicks.
#[component]
pub fn Snow() -> Element {
    let runtime = use_runtime();
    let Looks(looks) = use_context();
    let wanted = use_hook(move || {
        let store = runtime.online().store();
        store
            .settings
            .get("snow")
            .and_then(serde_json::Value::as_bool)
            != Some(false)
    });
    if !wanted || !is_on() || looks.read().reduce_motion {
        return rsx! {};
    }
    rsx! {
        // The outer box sticks to the top of the page, so the snow stays while Home scrolls.
        div { class: "ciel-snow", "aria-hidden": "true",
            div {
                for index in 0..FLAKES {
                    i { key: "{index}", style: flake(index) }
                }
            }
        }
    }
}

/// Where one flake falls, how big it is and how long it takes.
fn flake(index: u32) -> String {
    // Irrational steps spread the flakes without a random source.
    let part = |step: f32| (index as f32 * step).fract();
    let (across, start, size) = (part(0.618_034), part(0.754_878), part(0.569_84));
    let px = 2.4 + 4.0 * size;
    let seconds = 25.0 - 11.0 * size;
    format!(
        "left:{:.2}%;width:{px:.1}px;height:{px:.1}px;animation-duration:{seconds:.1}s;animation-delay:-{:.1}s",
        across * 100.0,
        start * seconds
    )
}

/// Plays the Christmas mix, unless something else was asked for meanwhile.
pub async fn play(runtime: Arc<Runtime>, toasts: Toasts) {
    let request = moods::ask();
    toasts.say(tr("Finding Christmas music…"));
    let online = runtime.online().clone();
    let got = tokio::task::spawn_blocking(move || christmas::mix(&online.youtube()?)).await;
    if !moods::still_asked(request) {
        return;
    }
    match got {
        Ok(Ok(tracks)) => {
            let from = actions::source("Christmas", SourceKind::Playlist, None);
            runtime.play_list(tracks, 0, from);
        }
        _ => toasts.say(tr("Couldn’t load Christmas music")),
    }
}
