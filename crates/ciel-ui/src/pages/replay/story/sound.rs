//! The song clip under each page. It pauses what was playing and resumes it when the clip
//! ends.

use std::{cell::RefCell, rc::Rc};

use ciel_core::{
    choices::{IN_PARTY, on},
    replay::Summary,
};
use ciel_runtime::{Runtime, replay::Heard};
use dioxus::prelude::*;
use tokio::sync::mpsc::unbounded_channel;

use super::super::{cards, cards::StoryPage};
use crate::state::{self, use_runtime};

/// The song the story paused for its sound, to resume when the sound ends.
type Interrupted = Rc<RefCell<Option<String>>>;

fn restore(runtime: &Runtime, interrupted: &Interrupted) {
    let Some(id) = interrupted.borrow_mut().take() else {
        return;
    };
    let now = runtime.snapshot().now;
    let same = now.track.is_some_and(|track| track.video_id == id);
    if same && !now.playing && !on(&IN_PARTY) {
        runtime.player().set_playing(true);
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Sound {
    /// The state of the page's clip.
    pub heard: Signal<Option<Heard>>,
    /// Increase to retry a clip that failed.
    pub retry: Signal<u32>,
}

/// Plays each page's clip while `wanted`, and none in a party.
pub(super) fn use_sound(
    summary: &Summary,
    pages: Vec<StoryPage>,
    at: Signal<usize>,
    wanted: Signal<bool>,
    paused: Signal<bool>,
    sharing: Signal<bool>,
) -> Sound {
    let runtime = use_runtime();
    let mut heard = use_signal(|| None::<Heard>);
    let retry = use_signal(|| 0_u32);
    let interrupted = use_hook(Interrupted::default);
    let (told, listening) = use_hook(|| {
        let (told, listening) = unbounded_channel();
        (told, Rc::new(RefCell::new(Some(listening))))
    });
    use_future(move || {
        let listening = listening.borrow_mut().take();
        async move {
            let Some(mut listening) = listening else {
                return;
            };
            while let Some(now) = listening.recv().await {
                heard.set(Some(now));
            }
        }
    });
    use_effect({
        let (runtime, summary) = (runtime.clone(), summary.clone());
        let interrupted = interrupted.clone();
        let now = use_context::<state::Heard>().now;
        move || {
            retry();
            let page = pages[at().min(pages.len() - 1)];
            let clip = cards::clip(&summary, page).filter(|_| wanted() && !on(&IN_PARTY));
            let Some(clip) = clip else {
                runtime.clips().stop();
                heard.set(None);
                restore(&runtime, &interrupted);
                return;
            };
            let playing = now.peek().clone();
            if playing.playing {
                *interrupted.borrow_mut() = playing.track.map(|track| track.video_id);
                runtime.player().set_playing(false);
            }
            let volume = match playing.muted {
                true => 0.0,
                false => playing.volume * 0.75,
            };
            let told = told.clone();
            let from = cards::clip_start(clip.duration_sec, page);
            let id = clip.video_id.clone();
            runtime.clips().play(id, from, volume as f32, move |now| {
                let _ = told.send(now);
            });
        }
    });
    use_effect({
        let runtime = runtime.clone();
        move || runtime.clips().pause(paused() || sharing())
    });
    use_drop(move || {
        runtime.clips().stop();
        restore(&runtime, &interrupted);
    });
    Sound { heard, retry }
}
