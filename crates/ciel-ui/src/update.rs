//! Software updates: checks GitHub ten seconds after start and every six hours, and shows
//! a popup once per new release. The installer is saved in the profile's `updates`
//! folder; "Install Now" runs it and closes Ciel.

use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    },
    time::Duration,
};

use ciel_core::updates::{self, Asset, RELEASES_PAGE, Update};
use ciel_platform::open;
use ciel_runtime::online::Online;
use dioxus::{core::spawn_forever, desktop::window, prelude::*};

use crate::i18n::{fill, tr};
use crate::{
    state::use_runtime,
    tray,
    ui::dialog::{Dialog, DialogButton},
};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// The build number, set in `.cargo/config.toml`.
pub const CODE: &str = env!("CIEL_VERSION_CODE");
const FIRST_CHECK: Duration = Duration::from_secs(10);
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Clone)]
pub enum Stage {
    Offered,
    /// Part done out of one, and how to stop it. None when the size isn't known.
    Downloading(Option<f64>, Arc<AtomicBool>),
    Ready(PathBuf),
    Failed(String),
}

impl PartialEq for Stage {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Offered, Self::Offered) => true,
            (Self::Downloading(a, one), Self::Downloading(b, two)) => {
                a == b && Arc::ptr_eq(one, two)
            }
            (Self::Ready(a), Self::Ready(b)) => a == b,
            (Self::Failed(a), Self::Failed(b)) => a == b,
            _ => false,
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct Offer {
    pub update: Update,
    pub stage: Stage,
    pub shown: bool,
}

/// The switch for test builds. A test build starts with it on.
pub const NIGHTLY_UPDATES: &str = "nightlyUpdates";

pub fn wants_nightly(online: &Online) -> bool {
    let chosen = online.desktop_switch(NIGHTLY_UPDATES);
    chosen.unwrap_or(updates::NIGHTLY.is_some())
}

/// The newer release found, or chosen in Settings.
#[derive(Clone, Copy)]
pub struct Updates(pub Signal<Option<Offer>>);

impl Updates {
    /// Shows a release, keeping what is already being done with it.
    pub fn offer(mut self, update: Update, shown: bool) {
        let mut offer = self.0.write();
        match offer.as_mut() {
            Some(kept) if kept.update.version == update.version => kept.shown |= shown,
            _ => {
                if let Some(Offer {
                    stage: Stage::Downloading(_, cancel),
                    ..
                }) = offer.as_ref()
                {
                    cancel.store(true, Relaxed);
                }
                *offer = Some(Offer {
                    update,
                    stage: Stage::Offered,
                    shown: true,
                });
            }
        }
    }

    fn stage(mut self, stage: Stage) {
        if let Some(offer) = self.0.write().as_mut() {
            offer.stage = stage;
        }
    }

    fn hide(mut self) {
        if let Some(offer) = self.0.write().as_mut() {
            offer.shown = false;
        }
    }

    /// Whether the download that was given `cancel` is still the one wanted.
    fn wants(self, cancel: &Arc<AtomicBool>) -> bool {
        matches!(&*self.0.peek(), Some(Offer { stage: Stage::Downloading(_, now), .. })
            if Arc::ptr_eq(now, cancel))
    }

    fn download(self, asset: Asset, folder: PathBuf) {
        let cancel = Arc::new(AtomicBool::new(false));
        let size_known = asset.size.is_some();
        self.stage(Stage::Downloading(
            size_known.then_some(0.0),
            cancel.clone(),
        ));
        // In thousandths, read by the window as the file comes.
        let done = Arc::new(AtomicU32::new(0));
        spawn_forever(async move {
            let (read, stop) = (done.clone(), cancel.clone());
            let mut fetch = tokio::task::spawn_blocking(move || {
                updates::download(&asset, &folder, &stop, |fraction| {
                    read.store((fraction * 1000.0) as u32, Relaxed);
                })
            });
            let result = loop {
                tokio::select! {
                    result = &mut fetch => break result,
                    () = tokio::time::sleep(Duration::from_millis(200)) => {
                        if size_known && self.wants(&cancel) {
                            let part = f64::from(done.load(Relaxed)) / 1000.0;
                            self.stage(Stage::Downloading(Some(part), cancel.clone()));
                        }
                    }
                }
            };
            // Cancelled, or a newer release appeared meanwhile.
            if !self.wants(&cancel) {
                return;
            }
            self.stage(match result {
                Ok(Ok(file)) => Stage::Ready(file),
                Ok(Err(problem)) => Stage::Failed(format!("{problem:#}")),
                Err(_) => Stage::Failed(tr("The download stopped unexpectedly.").into()),
            });
        });
    }
}

pub fn use_update_checks() {
    let updates = use_context::<Updates>();
    let runtime = use_runtime();
    use_future(move || {
        let online = runtime.online().clone();
        let folder = online.profile().join("updates");
        async move {
            // An installer left from an earlier run; only the session that downloaded it
            // offers it.
            let _ = std::fs::remove_dir_all(&folder);
            tokio::time::sleep(FIRST_CHECK).await;
            loop {
                let nightly = wants_nightly(&online);
                let found =
                    tokio::task::spawn_blocking(move || updates::check(CURRENT, nightly)).await;
                match found {
                    Ok(Ok(Some(update))) => {
                        let known = updates.0.peek().as_ref().map(|o| o.update.version.clone());
                        if known.as_deref() != Some(update.version.as_str()) {
                            updates.offer(update, true);
                        }
                    }
                    // A failed check is ignored; the next one tries again.
                    Ok(Err(problem)) => eprintln!("update check: {problem:#}"),
                    _ => {}
                }
                tokio::time::sleep(EVERY).await;
            }
        }
    });
}

/// GitHub's release notes without pictures or heading marks.
fn plain(markdown: &str) -> String {
    // Releases end with a hidden note for the phone app.
    let mut shown = markdown.to_owned();
    while let Some(from) = shown.find("<!--") {
        let to = shown[from..]
            .find("-->")
            .map_or(shown.len(), |at| from + at + 3);
        shown.replace_range(from..to, "");
    }
    let lines = shown
        .lines()
        .filter(|line| !line.trim_start().starts_with("!["))
        .map(|line| line.trim_start_matches('#').trim_end().replace("**", ""));
    lines.collect::<Vec<_>>().join("\n").trim().to_owned()
}

#[component]
pub fn UpdateDialog() -> Element {
    let updates = use_context::<Updates>();
    let folder = use_runtime().online().profile().join("updates");
    let Some(offer) = (updates.0)().filter(|offer| offer.shown) else {
        return rsx! {};
    };
    let Update {
        version,
        notes,
        asset,
    } = offer.update;
    // A test build is "nightly 12", which is not a version number to compare.
    let older = !version.starts_with("nightly") && updates::is_newer(CURRENT, &version);
    let title = match older {
        true => fill("Go back to Ciel {version}?", &[("version", &version)]),
        false => fill("Ciel {version} is available", &[("version", &version)]),
    };
    let notes = notes.map(|n| plain(&n)).filter(|n| !n.is_empty());
    let downloading = matches!(offer.stage, Stage::Downloading(..));
    rsx! {
        Dialog {
            title,
            description: fill("You have {CURRENT}.", &[("CURRENT", &CURRENT)]),
            onclose: move |()| updates.hide(),
            actions: rsx! {
                // Version 2's releases are elsewhere, so there is no page to open for one.
                if !older {
                    DialogButton { onclick: move |()| { let _ = open::link(RELEASES_PAGE); }, {tr("Release page")} }
                }
                DialogButton {
                    focused: true,
                    onclick: move |()| {
                        if let Some(Offer { stage: Stage::Downloading(_, cancel), .. }) = &*updates.0.peek() {
                            cancel.store(true, Relaxed);
                        }
                        updates.stage(Stage::Offered);
                        updates.hide();
                    },
                    if downloading { {tr("Cancel")} } else { {tr("Later")} }
                }
                match (offer.stage.clone(), asset) {
                    (Stage::Offered | Stage::Failed(_), Some(asset)) => rsx! {
                        DialogButton {
                            primary: true,
                            onclick: move |()| updates.download(asset.clone(), folder.clone()),
                            {tr("Download")}
                        }
                    },
                    (Stage::Ready(file), _) => rsx! {
                        DialogButton {
                            primary: true,
                            onclick: move |()| match updates::install(&file) {
                                // Ciel then closes as usual, saving its place, before it is replaced.
                                Ok(()) => {
                                    tray::set_close_to_tray(false);
                                    window().close();
                                }
                                Err(problem) => updates.stage(Stage::Failed(
                                    fill("The installer didn’t start: {problem}", &[("problem", &problem)]),
                                )),
                            },
                            {tr("Install Now")}
                        }
                    },
                    _ => rsx! {},
                }
            },
            if let Some(notes) = notes {
                div { class: "max-h-64 overflow-y-auto type-callout text-secondary whitespace-pre-line", "{notes}" }
            }
            match &offer.stage {
                Stage::Downloading(part, _) => rsx! {
                    progress { class: "w-full", max: "1", value: part.map(|p| p.to_string()), "aria-label": tr("Downloading") }
                },
                Stage::Failed(why) => rsx! { p { class: "type-callout text-red", role: "alert", "{why}" } },
                _ => rsx! {},
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_lose_their_pictures_and_marks() {
        assert_eq!(
            plain("## What’s new\n- **Faster**\n![shot](a.png)\n<!-- ciel-release\n{} -->"),
            " What’s new\n- Faster".trim()
        );
    }
}
