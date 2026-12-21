//! Settings › Desktop › Backup: the phone's backup file written and read, and other
//! players' libraries brought in.

use std::{path::PathBuf, thread};

use anyhow::{Context, Result};
use ciel_core::backup::{self, players};
use serde_json::Value;
use slint::ComponentHandle;

use super::{Screen, tell};
use crate::{Account, App, Backup, Toast};

/// The settings files a backup carries, by the name they go under.
const FILES: [&str; 3] = ["settings", "playback", "desktop"];

pub(super) fn join(app: &App, screen: &Screen) {
    let view = app.global::<Backup>();
    let on = screen.clone();
    view.on_export(move || run(&on, "export", export));
    let on = screen.clone();
    view.on_restore(move || {
        run(&on, "restore", |screen| {
            let Some(file) = pick("Restore a Ciel backup")? else {
                return Ok(None);
            };
            restore(screen, &std::fs::read(file)?).map(Some)
        });
    });
    let on = screen.clone();
    view.on_import_player(move || {
        let signed_in = on.window.unwrap().global::<Account>().get_signed_in();
        run(&on, "player", move |screen| {
            let Some(file) = pick("Import another player’s library")? else {
                return Ok(None);
            };
            import_player(screen, &std::fs::read(file)?, signed_in).map(Some)
        });
    });
}

/// Does `work` away from the window, then says how it went.
fn run(
    screen: &Screen,
    what: &'static str,
    work: impl FnOnce(&Screen) -> Result<Option<String>> + Send + 'static,
) {
    screen
        .window
        .unwrap()
        .global::<Backup>()
        .set_busy(what.into());
    let screen = screen.clone();
    thread::spawn(move || {
        let done = work(&screen);
        let _ = screen.window.upgrade_in_event_loop(move |app| {
            app.global::<Backup>().set_busy("".into());
            match done {
                Ok(Some(said)) => app.global::<Toast>().invoke_say(said.into()),
                Ok(None) => {}
                Err(problem) => tell(&app, Err(problem)),
            }
        });
    });
}

fn pick(title: &str) -> Result<Option<PathBuf>> {
    #[cfg(windows)]
    return ciel_platform::folders::pick_file(title);
    #[cfg(not(windows))]
    return ciel_platform::mac::pick_file(title);
}

/// Writes the backup into Documents › Ciel and shows it there.
fn export(screen: &Screen) -> Result<Option<String>> {
    let values: Vec<(&str, Value)> = {
        let store = screen.online.store();
        let files = [&store.settings, &store.playback, &store.desktop];
        FILES
            .into_iter()
            .zip(files)
            .map(|(name, file)| (name, Value::Object(file.values().clone())))
            .collect()
    };
    let named: Vec<(&str, &Value)> = values.iter().map(|(name, v)| (*name, v)).collect();
    let file = {
        let kept = screen.replay.kept();
        backup::write(env!("CARGO_PKG_VERSION"), &named, &kept.sessions)
    };
    let folder = dirs::document_dir()
        .context("this computer has no Documents folder")?
        .join("Ciel");
    std::fs::create_dir_all(&folder)?;
    let path = folder.join(backup::suggested_name());
    std::fs::write(&path, serde_json::to_vec_pretty(&file)?)?;
    let _ = ciel_platform::open::reveal(&path);
    Ok(Some("Backup saved in Documents › Ciel.".into()))
}

fn restore(screen: &Screen, bytes: &[u8]) -> Result<String> {
    let read = backup::read(bytes)?;
    let plays = screen.replay.take_in(read.sessions);
    let mut settings = 0;
    {
        let mut store = screen.online.store();
        for (name, values) in &read.settings {
            let file = match name.as_str() {
                "settings" => &mut store.settings,
                "playback" => &mut store.playback,
                "desktop" => &mut store.desktop,
                _ => continue,
            };
            for (key, value) in values {
                file.set(key, value.clone());
                settings += 1;
            }
        }
        store.save()?;
    }
    refresh(screen);
    let mut said = format!("Restored {plays} plays and {settings} settings.");
    if settings > 0 {
        said.push_str(" Restart Ciel for every setting to show.");
    }
    Ok(said)
}

fn import_player(screen: &Screen, bytes: &[u8], signed_in: bool) -> Result<String> {
    let library = players::read(bytes, &std::env::temp_dir())?;
    let plays = screen.replay.take_in(library.sessions);
    let mut lists = library.playlists;
    if !library.liked.is_empty() {
        lists.push(("Liked songs (imported)".into(), library.liked));
    }
    let mut made = 0;
    if signed_in && !lists.is_empty() {
        let youtube = screen.online.youtube()?;
        for (name, ids) in &lists {
            match youtube.create_playlist(name, "Imported into Ciel", ids) {
                Ok(_) => made += 1,
                Err(problem) => eprintln!("import {name}: {problem:#}"),
            }
        }
    }
    refresh(screen);
    let mut said = format!("Imported {plays} plays");
    match (lists.len(), signed_in) {
        (0, _) => said.push('.'),
        (_, true) => said.push_str(&format!(" and {made} of {} playlists.", lists.len())),
        (n, false) => said.push_str(&format!(
            ". Sign in to YouTube Music to bring its {n} playlists too."
        )),
    }
    Ok(said)
}

/// Library's Replay cards count the new plays.
fn refresh(screen: &Screen) {
    let screen = screen.clone();
    let _ = screen.window.clone().upgrade_in_event_loop(move |app| {
        super::replay_cards::cards(&screen, &app);
    });
}
