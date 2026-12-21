//! `--tour`: pages and glass popups opened one after another in the real window, for filming
//! what the off-screen shoot can't show: blur and moving pictures. Nothing it shows is saved.

use std::{cell::Cell, rc::Rc, time::Duration};

use slint::{ComponentHandle, Timer, TimerMode};

use crate::{App, Discord, Look, Music, Pages, SoftwareUpdate};

/// Each step: the page, the popup over it, and how far the glass blurs, in dp.
type Step = (&'static str, &'static str, f32);
const CIEL: f32 = 5.0;
const STEPS: [Step; 14] = [
    // The welcome, shown again without being saved.
    ("welcome", "", CIEL),
    ("welcome", "", CIEL),
    ("welcome", "", CIEL),
    ("welcome", "", CIEL),
    ("/library", "", CIEL),
    ("/library", "", CIEL),
    ("/settings/account", "", CIEL),
    ("/settings/appearance", "", CIEL),
    ("/settings/appearance", "pipeline", CIEL),
    ("/settings/appearance", "pipeline", 0.0),
    ("/settings/appearance", "pipeline", 12.0),
    ("/settings/appearance", "pipeline", 20.0),
    ("/settings/desktop", "", CIEL),
    ("/settings/desktop", "", CIEL),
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

    // The Discord card's options show, without turning it on.
    app.global::<Discord>().set_on(true);
    let (window, step) = (app.as_weak(), Rc::new(Cell::new(0)));
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, STEP, move || {
        let (Some(app), Some((page, dialog, blur))) = (window.upgrade(), STEPS.get(step.get()))
        else {
            return;
        };
        if *dialog == "pipeline" {
            app.global::<crate::Pipeline>().invoke_open();
        }
        app.global::<Look>().set_glass_blur_dp(*blur);
        app.global::<Look>().set_welcomed(*page != "welcome");
        if *page != "welcome" && app.global::<Pages>().get_page() != *page {
            app.global::<Pages>().invoke_open((*page).into());
        }
        app.global::<Pages>().set_dialog((*dialog).into());
        step.set(step.get() + 1);
    });
    std::mem::forget(timer);
}
