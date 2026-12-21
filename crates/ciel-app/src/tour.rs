//! `--tour`: the glass popups opened one after another in the real window, for filming
//! the glass (the off-screen shoot has no blur). The strength it shows isn't saved.

use std::{cell::Cell, rc::Rc, time::Duration};

use slint::{ComponentHandle, Timer, TimerMode};

use crate::{App, Look, Music, Pages, SoftwareUpdate};

/// Each step: the popup and the Glass Strength, for this long.
const STEPS: [(&str, f32); 9] = [
    ("", 0.5),
    ("pipeline", 0.5),
    ("pipeline", 0.0),
    ("pipeline", 0.25),
    ("pipeline", 0.75),
    ("pipeline", 1.0),
    ("song-info", 0.5),
    ("update", 0.5),
    ("", 0.5),
];
const STEP: Duration = Duration::from_millis(2500);

pub fn start(app: &App) {
    let mut now = app.global::<Music>().get_now();
    if now.stream.is_empty() {
        now.stream = "FLAC · 44.1 kHz · 16-bit · Stereo · Local Storage".into();
        app.global::<Music>().set_now(now.clone());
    }
    app.global::<crate::Song>().invoke_load_info(now.item.id);
    let update = app.global::<SoftwareUpdate>();
    update.set_version("3.1.0".into());
    update.set_has_installer(true);
    update.set_has_notes(true);
    let notes = "## What's new\n- Liquid frost glass\n- **Glass Strength** in Appearance";
    update.set_notes(crate::screens::release_notes(notes));

    let (window, step) = (app.as_weak(), Rc::new(Cell::new(0)));
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, STEP, move || {
        let (Some(app), Some((dialog, strength))) = (window.upgrade(), STEPS.get(step.get()))
        else {
            return;
        };
        if *dialog == "pipeline" {
            app.global::<crate::Pipeline>().invoke_open();
        }
        app.global::<Look>().set_glass_blur_dp(*strength * 8.0);
        app.global::<Pages>().set_dialog((*dialog).into());
        step.set(step.get() + 1);
    });
    std::mem::forget(timer);
}
