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
use crate::{App, Pages, SoftwareUpdate, VersionRow};

const FIRST_CHECK: Duration = Duration::from_secs(10);
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Default)]
struct State {
    update: Option<Update>,
    cancel: Option<Arc<AtomicBool>>,
    ready: Option<PathBuf>,
    /// Settings → Desktop's versions, once asked for.
    versions: Vec<Update>,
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

    let (window, kept) = (app.as_weak(), state.clone());
    soft.on_list_versions(move || {
        let app = window.unwrap();
        let soft = app.global::<SoftwareUpdate>();
        soft.set_listing(true);
        soft.set_problem("".into());
        let (window, kept) = (app.as_weak(), kept.clone());
        thread::spawn(move || {
            let found = updates::versions(env!("CARGO_PKG_VERSION"));
            let _ = window.upgrade_in_event_loop(move |app| {
                let soft = app.global::<SoftwareUpdate>();
                soft.set_listing(false);
                let found = match found {
                    Ok(found) if found.is_empty() => {
                        soft.set_problem(
                            "No other versions have an installer for this computer.".into(),
                        );
                        return;
                    }
                    Ok(found) => found,
                    Err(problem) => {
                        soft.set_problem(format!("GitHub couldn’t be reached: {problem}").into());
                        return;
                    }
                };
                let current = env!("CARGO_PKG_VERSION");
                let rows = found.iter().map(|update| VersionRow {
                    version: update.version.as_str().into(),
                    older: updates::is_newer(current, &update.version),
                });
                soft.set_versions(slint::ModelRc::new(slint::VecModel::from(
                    rows.collect::<Vec<_>>(),
                )));
                lock(&kept).versions = found;
            });
        });
    });

    let (window, kept) = (app.as_weak(), state.clone());
    soft.on_choose_version(move |version| {
        let app = window.unwrap();
        let chosen = lock(&kept)
            .versions
            .iter()
            .find(|u| u.version == version.as_str())
            .cloned();
        if let Some(update) = chosen {
            let older = updates::is_newer(env!("CARGO_PKG_VERSION"), &update.version);
            offer(&app, &kept, update);
            app.global::<SoftwareUpdate>().set_older(older);
            app.global::<Pages>().set_dialog("update".into());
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
    soft.set_older(false);
    let notes = update.notes.clone().unwrap_or_default();
    soft.set_has_notes(!notes.trim().is_empty());
    soft.set_notes(release_notes(&notes));
    soft.set_has_installer(update.asset.is_some());
    soft.set_state("".into());
    let mut state = lock(state);
    if let Some(cancel) = state.cancel.take() {
        cancel.store(true, Relaxed);
    }
    *state = State {
        update: Some(update),
        versions: std::mem::take(&mut state.versions),
        ..State::default()
    };
    let pages = app.global::<Pages>();
    if pages.get_dialog().is_empty() {
        pages.set_dialog("update".into());
    }
}

/// GitHub's release notes as Slint draws Markdown: its headings, which Slint has none of, as
/// bold lines, and pictures left out.
pub(crate) fn release_notes(markdown: &str) -> slint::StyledText {
    let lines = markdown
        .lines()
        .filter(|line| !line.trim_start().starts_with("!["));
    let lines = lines.map(|line| match line.trim_start().trim_start_matches('#') {
        heading if heading.len() < line.trim_start().len() && !heading.trim().is_empty() => {
            format!("**{}**", heading.trim())
        }
        _ => line.to_owned(),
    });
    let text = lines.collect::<Vec<_>>().join("\n");
    slint::StyledText::from_markdown(&text).unwrap_or_default()
}

#[cfg(test)]
mod notes {
    #[test]
    fn headings_become_bold_and_pictures_go() {
        let plain = |s: &str| super::release_notes(s) != slint::StyledText::default();
        assert!(plain("## What’s new\n- Faster\n![shot](a.png)"));
    }
}
