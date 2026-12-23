//! "Reset Ciel": the app restarts and erases what it kept before anything opens it, so it
//! comes up like a new install. Songs saved to the computer stay.

use std::{env, fs, io, path::Path, process::Command, thread, time::Duration};

use anyhow::{Context, Result};
use ciel_core::{identity::Identity, store::Library};
use dioxus::prelude::*;

use crate::i18n::tr;
use crate::{
    app_icon,
    icons::Icon,
    pages::settings::kit::LinkRow,
    state::use_runtime,
    ui::dialog::{Dialog, DialogButton},
};

/// Left in the profile to ask the next start for the wipe.
const ASKED: &str = "fresh-start";
/// Kept: the AI models are only downloads, and shortcuts point at the icons.
const KEPT: [&str; 3] = [ASKED, "models", "icons"];

/// Starts Ciel again and closes this copy at once, so nothing is saved back.
fn restart(profile: &Path) -> Result<()> {
    fs::write(profile.join(ASKED), [])?;
    let preview = env::args()
        .skip(1)
        .filter(|arg| arg.starts_with("--preview-profile"));
    Command::new(env::current_exe()?).args(preview).spawn()?;
    std::process::exit(0);
}

/// Does the wipe if Settings asked for one. Runs before anything opens the profile.
pub fn wipe_if_asked(identity: &Identity) -> Result<()> {
    let profile = identity.profile()?;
    if !profile.join(ASKED).exists() {
        return Ok(());
    }
    ciel_platform::one_copy::wait_until_closed(&identity.app_id)?;
    let library = Library::open(&profile, identity.music())?.root;
    // The webview's helper processes can hold their files a moment longer.
    let mut done = erase(&profile, &library);
    for _ in 0..50 {
        if done.is_ok() {
            break;
        }
        thread::sleep(Duration::from_millis(100));
        done = erase(&profile, &library);
    }
    let _ = ciel_platform::startup::set_opens_at_sign_in(&identity.app_id, false);
    // Removed even after a failure, so Ciel can't get stuck failing to open.
    fs::remove_file(profile.join(ASKED))?;
    done.context("Reset couldn’t erase everything. Open Ciel again.")
}

/// The profile, and the settings and cache of a library kept outside it. A library's
/// songs, with their art and lyrics, stay.
fn erase(profile: &Path, library: &Path) -> io::Result<()> {
    for entry in fs::read_dir(profile)? {
        let path = entry?.path();
        if path == library || KEPT.iter().any(|name| path.ends_with(name)) {
            continue;
        }
        match path.is_dir() {
            true => fs::remove_dir_all(&path)?,
            false => fs::remove_file(&path)?,
        }
    }
    for folder in ["config", "cache"] {
        match fs::remove_dir_all(library.join(folder)) {
            Err(problem) if problem.kind() != io::ErrorKind::NotFound => return Err(problem),
            _ => {}
        }
    }
    Ok(())
}

/// The Settings row and its question.
#[component]
pub fn ResetRow() -> Element {
    let runtime = use_runtime();
    let mut asking = use_signal(|| false);
    let mut problem = use_signal(String::new);
    let reset = use_callback(move |()| {
        let online = runtime.online();
        app_icon::show_on_shortcuts(online, app_icon::CHOICES[0].id);
        if let Err(failed) = restart(online.profile()) {
            problem.set(format!("Ciel couldn’t restart: {failed:#}"));
        }
    });
    rsx! {
        LinkRow {
            lead: rsx! { Icon { name: "Trash", size: 20 } },
            title: tr("Reset Ciel"),
            value: tr("Start over like a new install"),
            onclick: move |()| asking.set(true),
        }
        if asking() {
            Dialog {
                title: tr("Reset Ciel?"),
                description: if problem().is_empty() {
                    tr("Erases settings, taste, Wrapped, history, sign-ins and paired devices, then starts again like a new install.\nSongs you saved stay. To keep the rest, back it up first in Settings › Desktop.").to_owned()
                } else {
                    problem()
                },
                onclose: move |()| asking.set(false),
                actions: rsx! {
                    DialogButton { focused: true, onclick: move |()| asking.set(false), {tr("Cancel")} }
                    DialogButton { primary: true, onclick: move |()| reset.call(()), {tr("Reset")} }
                },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reset_keeps_saved_songs_and_models_only() {
        let profile = env::temp_dir().join(format!("ciel-reset-{}", std::process::id()));
        let library = profile.join("CielLibrary");
        let files = [
            "ciel-desktop.json",
            "replay.jsonl",
            "webview/cookies",
            "models/beat.onnx",
            "CielLibrary/config/settings.json",
            "CielLibrary/cache/a",
            "CielLibrary/songs/a.m4a",
        ];
        for file in files {
            let path = profile.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        }
        erase(&profile, &library).unwrap();
        let kept: Vec<&str> = files
            .into_iter()
            .filter(|file| profile.join(file).exists())
            .collect();
        fs::remove_dir_all(&profile).unwrap();
        assert_eq!(kept, ["models/beat.onnx", "CielLibrary/songs/a.m4a"]);
    }
}
