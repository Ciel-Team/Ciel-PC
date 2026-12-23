//! Brings data over from version 2. Most of it is already in the shared files. The rest
//! was in its browser storage, which version 2.1.0 exports to `migration/migration.json`
//! in the profile (see `HANDOFF.md`). Without an export, settings are read from the
//! storage directly. Version 2's data is never changed, and nothing already saved here is
//! replaced.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Component, Path, PathBuf},
};

use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    replay::{self, Session},
    store::Store,
};

mod browser;
mod convert;

pub use convert::settings;

pub const FOLDER: &str = "migration";
/// Where the imported export's time is kept, so a newer export is imported again.
const DONE: &str = "migratedFrom2x";
/// Where the songs version 2 kept inside itself go, under the Music folder's Ciel.
pub const LOCAL_FOLDER: &str = "From Ciel 2";

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Export {
    pub version: u32,
    pub app: String,
    pub exported_at: i64,
    pub local_storage: HashMap<String, String>,
    pub replay: Vec<Value>,
    pub local_music: Vec<LocalSong>,
}

/// A song added to version 2's Local Music: Version 2 kept the file itself, written out
/// beside the export.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LocalSong {
    pub name: String,
    /// Relative to the migration folder.
    pub file: String,
}

#[derive(Debug, Default, PartialEq)]
pub struct Carried {
    pub settings: usize,
    pub sessions: usize,
    pub songs: usize,
}

/// Whether version 2 was used here: its browser storage is in the profile.
pub fn used_two(profile: &Path) -> bool {
    profile.join("Local Storage").is_dir()
}

pub fn export_file(profile: &Path) -> PathBuf {
    profile.join(FOLDER).join("migration.json")
}

fn carry_settings(store: &mut Store, local: &HashMap<String, String>) -> usize {
    let mut carried = 0;
    for (key, value) in settings(local) {
        if store.settings.get(key).is_none() {
            store.settings.set(key, value);
            carried += 1;
        }
    }
    carried
}

/// With no export, once: what the browser storage holds. Replay and Local Music's songs
/// are in another database, which only an export brings.
fn import_browser(profile: &Path, store: &mut Store) -> Result<Option<Carried>> {
    if store.settings.get(DONE).is_some() || !used_two(profile) {
        return Ok(None);
    }
    let local = browser::local_storage(profile)?;
    let carried = Carried {
        settings: carry_settings(store, &local),
        ..Carried::default()
    };
    // Older than any export, so a later export is still imported.
    store.settings.set(DONE, json!(0));
    store.save()?;
    Ok((carried.settings > 0).then_some(carried))
}

/// Imports whatever has not been imported yet. `None` when there is nothing.
pub fn import(profile: &Path, store: &mut Store, music: &Path) -> Result<Option<Carried>> {
    let Ok(text) = fs::read_to_string(export_file(profile)) else {
        return import_browser(profile, store);
    };
    let export: Export = serde_json::from_str(&text).context("2.x's export can't be read")?;
    if store.settings.get(DONE).and_then(Value::as_i64) == Some(export.exported_at) {
        return Ok(None);
    }
    let mut carried = Carried {
        settings: carry_settings(store, &export.local_storage),
        ..Carried::default()
    };
    let file = profile.join("replay.jsonl");
    let mut known: HashSet<String> = replay::load(&file)
        .into_iter()
        .map(|session| session.id)
        .collect();
    for session in export
        .replay
        .into_iter()
        .filter_map(|value| serde_json::from_value::<Session>(value).ok())
    {
        if known.insert(session.id.clone()) {
            replay::add(&file, &session)?;
            carried.sessions += 1;
        }
    }
    carried.songs = copy_songs(
        &profile.join(FOLDER),
        &export.local_music,
        &music.join(LOCAL_FOLDER),
    )?;
    if carried.songs > 0 {
        show_in_local_music(store, &music.join(LOCAL_FOLDER));
    }
    store.settings.set(DONE, json!(export.exported_at));
    store.save()?;
    Ok(Some(carried))
}

/// Adds a folder to the ones Local Music reads.
fn show_in_local_music(store: &mut Store, folder: &Path) {
    let kept = store.settings.get("localMusic").cloned();
    let mut local = kept.unwrap_or_else(|| json!({}));
    let folder = json!(folder.to_string_lossy());
    let folders = local["folders"].as_array().cloned().unwrap_or_default();
    if !folders.contains(&folder) {
        local["folders"] = json!([folders, vec![folder]].concat());
        store.settings.set("localMusic", local);
    }
}

/// Copies the songs version 2 kept inside itself to a folder Local Music reads.
fn copy_songs(from: &Path, songs: &[LocalSong], to: &Path) -> Result<usize> {
    let mut copied = 0;
    for song in songs {
        let source = from.join(&song.file);
        // The name is version 2's, so it can't climb out of the folder.
        let name = Path::new(&song.name)
            .file_name()
            .map(|name| name.to_owned());
        let inside = Path::new(&song.file)
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
        let (Some(name), true) = (name, inside && source.is_file()) else {
            continue;
        };
        let target = to.join(name);
        if target.exists() {
            continue;
        }
        fs::create_dir_all(to)?;
        fs::copy(&source, &target)?;
        copied += 1;
    }
    Ok(copied)
}

#[cfg(test)]
mod tests;
