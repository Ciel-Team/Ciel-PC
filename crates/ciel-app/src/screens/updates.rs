//! Software updates: GitHub's latest release is read ten seconds after Ciel opens and
//! every six hours after, and the popup opens by itself once a session for each newer
//! one. The installer goes into the profile's `updates` folder; Install Now runs it
//! quietly and closes Ciel, which the installer then opens again, as 2.x's did.

use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread,
    time::{Duration, Instant},
};

use ciel_core::updates::{self, RELEASES_PAGE, Update};
use slint::ComponentHandle;

use super::Screen;
use crate::{App, Pages, SoftwareUpdate};

const FIRST_CHECK: Duration = Duration::from_secs(10);
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Default)]
struct State {
    update: Option<Update>,
    cancel: Option<Arc<AtomicBool>>,
    ready: Option<PathBuf>,
}

pub fn join(app: &App, screen: &Screen) {
    let folder = screen.online.profile().join("updates");
    // Leftovers from an earlier session: only the session that downloaded one offers it.
    let _ = fs::remove_dir_all(&folder);
    let state = Arc::new(Mutex::new(State::default()));
    let soft = app.global::<SoftwareUpdate>();
    soft.set_current(env!("CARGO_PKG_VERSION").into());

    let (window, kept) = (app.as_weak(), state.clone());
    thread::spawn(move || {
        thread::sleep(FIRST_CHECK);
        loop {
            match updates::check(env!("CARGO_PKG_VERSION")) {
                Ok(Some(update)) => {
                    let kept = kept.clone();
                    let found = window.upgrade_in_event_loop(move |app| offer(&app, &kept, update));
                    if found.is_err() {
                        return;
                    }
                }
                Ok(None) => {}
                // A failed check changes nothing; the next one tries again.
                Err(problem) => eprintln!("update check: {problem:#}"),
            }
            thread::sleep(EVERY);
        }
    });

    let (window, kept) = (app.as_weak(), state.clone());
    soft.on_download(move || {
        let app = window.unwrap();
        let mut state = lock(&kept);
        let Some(asset) = state
            .update
            .as_ref()
            .and_then(|update| update.asset.clone())
        else {
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        state.cancel = Some(cancel.clone());
        let soft = app.global::<SoftwareUpdate>();
        soft.set_state("downloading".into());
        soft.set_fraction(if asset.size.is_some() { 0.0 } else { -1.0 });
        let (window, kept, folder) = (app.as_weak(), kept.clone(), folder.clone());
        thread::spawn(move || {
            let mut told = Instant::now();
            let progress = |fraction: f64| {
                if told.elapsed() >= Duration::from_millis(150) {
                    told = Instant::now();
                    let _ = window.upgrade_in_event_loop(move |app| {
                        app.global::<SoftwareUpdate>().set_fraction(fraction as f32);
                    });
                }
            };
            let done = updates::download(&asset, &folder, &cancel, progress);
            let _ = window.upgrade_in_event_loop(move |app| {
                let soft = app.global::<SoftwareUpdate>();
                let mut state = lock(&kept);
                // Cancelled, or a newer release came along meanwhile.
                if !state
                    .cancel
                    .as_ref()
                    .is_some_and(|now| Arc::ptr_eq(now, &cancel))
                {
                    return;
                }
                state.cancel = None;
                match done {
                    Ok(file) => {
                        state.ready = Some(file);
                        soft.set_state("ready".into());
                    }
                    Err(problem) => {
                        soft.set_state("failed".into());
                        soft.set_problem(problem.to_string().into());
                    }
                }
            });
        });
    });

    let (window, kept) = (app.as_weak(), state.clone());
    soft.on_cancel(move || {
        if let Some(cancel) = lock(&kept).cancel.take() {
            cancel.store(true, Relaxed);
        }
        window
            .unwrap()
            .global::<SoftwareUpdate>()
            .set_state("".into());
    });

    let (window, kept) = (app.as_weak(), state.clone());
    soft.on_install(move || {
        let Some(file) = lock(&kept).ready.clone() else {
            return;
        };
        // 2.x's NSIS switches, which installer/ciel.nsi takes too: /S quietly, --force-run to reopen.
        match Command::new(&file)
            .args(["--updated", "/S", "--force-run"])
            .spawn()
        {
            // Ciel then closes as usual, saving its place, before the installer replaces it.
            Ok(_) => {
                let _ = slint::quit_event_loop();
            }
            Err(problem) => {
                let app = window.unwrap();
                let soft = app.global::<SoftwareUpdate>();
                soft.set_state("failed".into());
                soft.set_problem(format!("The installer didn’t start: {problem}").into());
            }
        }
    });

    soft.on_open_releases(|| {
        let _ = Command::new("explorer").arg(RELEASES_PAGE).spawn();
    });
}

fn lock(state: &Mutex<State>) -> std::sync::MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A newer release: shown, and the popup opened unless it was already for this one.
fn offer(app: &App, state: &Mutex<State>, update: Update) {
    let soft = app.global::<SoftwareUpdate>();
    if soft.get_version() == update.version.as_str() {
        return;
    }
    soft.set_version(update.version.as_str().into());
    soft.set_notes(update.notes.clone().unwrap_or_default().into());
    soft.set_has_installer(update.asset.is_some());
    soft.set_state("".into());
    let mut state = lock(state);
    if let Some(cancel) = state.cancel.take() {
        cancel.store(true, Relaxed);
    }
    *state = State {
        update: Some(update),
        ..State::default()
    };
    let pages = app.global::<Pages>();
    if pages.get_dialog().is_empty() {
        pages.set_dialog("update".into());
    }
}
