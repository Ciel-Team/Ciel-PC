//! Media keys and the system "now playing" card: Windows media controls, macOS Now
//! Playing and Linux MPRIS.

use std::{cell::RefCell, rc::Rc};

use ciel_core::player::Repeat;
use ciel_runtime::{Runtime, player::Now};
use dioxus::prelude::*;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use crate::state::{Heard, use_runtime};

#[cfg_attr(windows, path = "media_keys/windows.rs")]
#[cfg_attr(not(windows), path = "media_keys/others.rs")]
mod system;

/// What was pressed there. Windows only sends some of these.
pub use ciel_platform::media::Press;

fn obey(runtime: &Runtime, press: Press) {
    let player = runtime.player();
    match press {
        Press::Play => player.set_playing(true),
        Press::Pause => player.set_playing(false),
        Press::Toggle => player.play_pause(),
        Press::Next => runtime.next(),
        Press::Previous => runtime.back(),
        Press::Seek(to) => player.seek(to),
        Press::Skip(by) => {
            let at = f64::from(runtime.snapshot().now.position);
            player.seek((at + by).max(0.0));
        }
        Press::Raise => {
            let window = dioxus::desktop::window();
            window.set_minimized(false);
            window.set_visible(true);
            window.set_focus();
        }
        Press::Quit => dioxus::desktop::window().close(),
    }
}

/// Updates the system card and handles its buttons.
pub fn use_media_keys() {
    let runtime = use_runtime();
    let heard = use_context::<Heard>();
    let (keys, asked) = use_hook(|| {
        let (say, hear): (UnboundedSender<Press>, _) = unbounded_channel();
        (
            Rc::new(RefCell::new(system::Keys::new(say))),
            Rc::new(RefCell::new(Some(hear))),
        )
    });
    use_future(move || {
        let (runtime, asked) = (runtime.clone(), asked.clone());
        async move {
            let Some(mut asked) = asked.borrow_mut().take() else {
                return;
            };
            while let Some(press) = asked.recv().await {
                obey(&runtime, press);
            }
        }
    });
    use_effect(move || {
        let now: Now = heard.now.read().clone();
        let (entries, at) = &*heard.queue.read();
        let has_next = at + 1 < entries.len() || now.repeat == Repeat::All;
        keys.borrow_mut().show(&now, has_next);
    });
}
