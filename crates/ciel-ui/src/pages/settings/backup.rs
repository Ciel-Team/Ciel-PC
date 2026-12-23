//! Settings › Desktop › Backup: the phone's backup file written and read, and other
//! players' libraries brought in.

use std::path::Path;

use anyhow::Result;
use ciel_core::{
    backup::{self, players},
    model::Track,
};
use ciel_runtime::{Runtime, own_library};
use dioxus::prelude::*;
use serde_json::Value;

use super::{
    drive::GoogleDrive,
    kit::{GROUP, HEADING, ROW, ROW_DETAIL, ROW_TEXT, SECONDARY_BUTTON},
};
use crate::i18n::{fill, tr};
use crate::state::use_runtime;

#[derive(Clone, Copy)]
enum Job {
    Save,
    Restore,
    Import,
}

const ROWS: [(Job, &str, &str, &str); 3] = [
    (
        Job::Save,
        "Back Up",
        "Your Wrapped and settings in one file the phone app reads too. Sign-ins are left out.",
        "Save…",
    ),
    (
        Job::Restore,
        "Restore",
        "Bring in a backup from this computer or the phone.",
        "Open…",
    ),
    (
        Job::Import,
        "Import From Another Player",
        "Plays, likes and playlists.",
        "Choose…",
    ),
];

#[component]
pub fn Backup() -> Element {
    let runtime = use_runtime();
    let mut said = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let run = use_callback(move |job: Job| {
        if *busy.peek() {
            return;
        }
        busy.set(true);
        said.set(String::new());
        let runtime = runtime.clone();
        spawn(async move {
            let picker = rfd::AsyncFileDialog::new();
            let file = match job {
                Job::Save => {
                    let named = picker.set_file_name(backup::suggested_name());
                    named.save_file().await
                }
                Job::Restore => {
                    let only = picker.add_filter(tr("Ciel backup"), &["json", "gz"]);
                    only.pick_file().await
                }
                Job::Import => picker.pick_file().await,
            };
            if let Some(file) = file {
                let path = file.path().to_owned();
                let done = tokio::task::spawn_blocking(move || work(&runtime, job, &path));
                said.set(match done.await {
                    Ok(Ok(text)) => text,
                    Ok(Err(problem)) => format!("{problem:#}"),
                    Err(problem) => problem.to_string(),
                });
            }
            busy.set(false);
        });
    });
    rsx! {
        h2 { class: HEADING, {tr("Backup")} }
        section { class: GROUP,
            for (job, title, detail, action) in ROWS.map(|(job, title, detail, action)| (job, tr(title), tr(detail), tr(action))) {
                div { key: "{title}", class: "{ROW} gap-3",
                    span { class: ROW_TEXT,
                        span { "{title}" }
                        span { class: ROW_DETAIL, "{detail}" }
                    }
                    button {
                        r#type: "button",
                        class: SECONDARY_BUTTON,
                        disabled: busy(),
                        onclick: move |_| run.call(job),
                        "{action}"
                    }
                }
            }
        }
        if !said().is_empty() {
            p { class: "mx-4 mt-2 type-callout text-secondary", role: "status", "{said}" }
        }
        GoogleDrive {}
    }
}

fn work(runtime: &Runtime, job: Job, path: &Path) -> Result<String> {
    match job {
        Job::Save => save(runtime, path),
        Job::Restore => restore(runtime, &std::fs::read(path)?),
        Job::Import => import(runtime, &std::fs::read(path)?),
    }
}

/// The settings files a backup carries, by name.
pub(super) fn settings_files(runtime: &Runtime) -> Vec<(&'static str, Value)> {
    let store = runtime.online().store();
    let files = [
        ("settings", &store.settings),
        ("playback", &store.playback),
        ("desktop", &store.desktop),
    ];
    files
        .map(|(name, file)| (name, Value::Object(file.values().clone())))
        .into()
}

fn save(runtime: &Runtime, path: &Path) -> Result<String> {
    let values = settings_files(runtime);
    let named: Vec<(&str, &Value)> = values.iter().map(|(name, v)| (*name, v)).collect();
    let file = backup::write(
        env!("CARGO_PKG_VERSION"),
        &named,
        &runtime.replay().sessions(),
    );
    std::fs::write(path, serde_json::to_vec_pretty(&file)?)?;
    Ok(tr("Backup saved.").to_owned())
}

pub(super) fn restore(runtime: &Runtime, bytes: &[u8]) -> Result<String> {
    let read = backup::read(bytes)?;
    let plays = runtime.replay().take_in(read.sessions);
    let mut settings = 0;
    {
        let mut store = runtime.online().store();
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
    let mut said = fill(
        "Restored {plays} plays and {settings} settings.",
        &[("plays", &plays), ("settings", &settings)],
    );
    if settings > 0 {
        said.push_str(tr(" Restart Ciel for every setting to show."));
    }
    Ok(said)
}

fn import(runtime: &Runtime, bytes: &[u8]) -> Result<String> {
    let library = players::read(bytes, &std::env::temp_dir())?;
    let plays = runtime.replay().take_in(library.sessions);
    let signed_in = runtime.online().cookies().is_some();
    if !signed_in {
        let songs = |ids: &[String]| -> Vec<Track> {
            ids.iter()
                .filter_map(|id| library.songs.get(id).cloned())
                .collect()
        };
        for (name, ids) in &library.playlists {
            own_library::new_playlist(runtime.online(), name, songs(ids));
        }
        own_library::like_all(runtime.online(), songs(&library.liked));
        return Ok(format!(
            "Imported {plays} plays, {} liked songs and {} playlists.",
            library.liked.len(),
            library.playlists.len(),
        ));
    }
    let mut lists = library.playlists;
    if !library.liked.is_empty() {
        lists.push((tr("Liked songs (imported)").into(), library.liked));
    }
    let mut made = 0;
    if !lists.is_empty() {
        let youtube = runtime.online().youtube()?;
        for (name, ids) in &lists {
            match youtube.create_playlist(name, tr("Imported into Ciel"), ids) {
                Ok(_) => made += 1,
                Err(problem) => eprintln!("import {name}: {problem:#}"),
            }
        }
    }
    let said = match lists.len() {
        0 => "Imported {plays} plays.",
        _ => "Imported {plays} plays and {made} of {all} playlists.",
    };
    let all = lists.len();
    Ok(fill(
        said,
        &[("plays", &plays), ("made", &made), ("all", &all)],
    ))
}
