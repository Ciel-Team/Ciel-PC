//! Music videos: which song has one, the muted video element kept in step with the audio,
//! and its quality.

mod quality;
mod source;

use std::time::Duration;

use ciel_core::youtube::Picture;
use ciel_runtime::player::local;
use dioxus::prelude::*;

pub use quality::QualitySwitcher;

use crate::state::{Heard, use_runtime};

/// The setting holding the chosen height, as earlier version 3.0 builds used.
const KEPT: &str = "videoHeight";
/// The highest quality "Auto" picks.
const AUTO: u32 = 1080;
/// The small picture in the player bar.
pub const MINI: u32 = 144;
const SYNC: Duration = Duration::from_millis(250);

/// Keeps the video in step with the audio: jumps if far off, adjusts speed if close.
const FOLLOW: &str = "for (const v of document.querySelectorAll('video[data-ciel-video]')) {
  if (v.readyState < 1 || v.seeking) continue;
  const drift = v.currentTime - at;
  if (Math.abs(drift) > 0.35 || !moving) {
    if (Math.abs(drift) > 0.02) v.currentTime = at;
    v.playbackRate = 1;
  } else v.playbackRate = 1 + (Math.abs(drift) > 0.02 ? Math.max(-0.1, Math.min(0.1, -drift)) : 0);
  if (!moving && !v.paused) v.pause(); else if (moving && v.paused) v.play().catch(() => {});
}";

#[derive(Clone, Copy)]
pub struct Video {
    /// The playing song's video, once known.
    found: Signal<Option<(String, Picture)>>,
    /// The chosen height; `None` is Auto.
    chosen: Signal<Option<u32>>,
}

impl Video {
    /// What the song's video comes in, when it has one.
    pub fn of(self, id: &str) -> Option<Picture> {
        let found = self.found.read();
        let (of, picture) = found.as_ref()?;
        (of == id).then(|| picture.clone())
    }
}

/// Finds the current song's video, serves it to the page and keeps it in step. Call once,
/// at the root, after the player is being followed.
pub fn use_video() {
    let runtime = use_runtime();
    let heard = use_context::<Heard>();
    let chosen = use_signal({
        let runtime = runtime.clone();
        move || {
            let store = runtime.online().store();
            let kept = store.settings.get(KEPT).and_then(|v| v.as_u64());
            kept.map(|height| height as u32)
                .filter(|height| *height > 0)
        }
    });
    let mut found = use_signal(|| None::<(String, Picture)>);
    use_context_provider(move || Video { found, chosen });
    source::use_source();
    let playing = use_memo(move || {
        let track = heard.now.read().track.clone();
        track
            .map(|track| track.video_id)
            .filter(|id| local::is_youtube(id))
    });
    let looking = runtime.clone();
    use_resource(move || {
        let (runtime, id) = (looking.clone(), playing());
        async move {
            found.set(None);
            let id = id?;
            let asked = id.clone();
            let picture = tokio::task::spawn_blocking(move || {
                runtime.online().youtube().ok()?.picture(&asked)
            });
            found.set(picture.await.ok().flatten().map(|picture| (id, picture)));
            Some(())
        }
    });
    use_future(move || {
        let runtime = runtime.clone();
        async move {
            loop {
                tokio::time::sleep(SYNC).await;
                if found.peek().is_none() {
                    continue;
                }
                if let Some((_, at, moving)) = runtime.player().clock.now() {
                    document::eval(&format!(
                        "((at, moving) => {{ {FOLLOW} }})({at:.3}, {moving})"
                    ));
                }
            }
        }
    });
}

/// The picture of the playing song's video; `mini` is the player bar's small one.
#[component]
pub fn Surface(id: String, #[props(default)] mini: bool, class: &'static str) -> Element {
    let video = use_context::<Video>();
    let height = match mini {
        true => MINI,
        false => (video.chosen)().unwrap_or(AUTO),
    };
    rsx! {
        video { key: "{id}-{height}",
            class,
            src: "/ciel-video/{id}/{height}",
            muted: true,
            preload: "auto",
            "playsinline": "true",
            "disablepictureinpicture": "true",
            "data-ciel-video": "true",
            "aria-hidden": "true",
        }
    }
}
