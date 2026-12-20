//! Moving over from 2.x. Most of what 2.x keeps is already in the six shared files; the
//! rest lived in its browser's storage, which only 2.x can read. 2.1.0 writes that out
//! as `migration/migration.json` in the profile (`docs/migration.md`), and this carries
//! it in. The export is never changed, and nothing 3.0 has already saved is replaced.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Component, Path, PathBuf},
};

use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    replay::{self, Session},
    store::Store,
};

pub const FOLDER: &str = "migration";
/// Where the export's time is kept once carried in, so a newer export is read again.
const DONE: &str = "migratedFrom2x";
/// Where the songs 2.x kept inside itself go, under the Music folder's Ciel.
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

/// A song added to 2.x's Local Music: 2.x kept the file itself, written out beside the export.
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

fn parsed(local: &HashMap<String, String>, key: &str) -> Option<Value> {
    local
        .get(key)
        .and_then(|text| serde_json::from_str(text).ok())
}

/// 2.x's browser settings, as 3.0 keeps them in `settings.json`.
pub fn settings(local: &HashMap<String, String>) -> Vec<(&'static str, Value)> {
    let mut out = Vec::new();
    let text = |key: &str| local.get(key).cloned();
    let mut look = Map::new();
    for (ours, theirs) in [
        ("theme", "ciel:theme"),
        ("palette", "app.ciel.haze:palette:v1"),
        ("accent", "app.ciel.haze:accent:v1"),
    ] {
        if let Some(value) = text(theirs) {
            look.insert(ours.into(), json!(value));
        }
    }
    let flags = [
        ("liveBackground", "app.ciel.haze:live-background:v1", "on"),
        ("sidebarCollapsed", "ciel:sidebar-collapsed", "1"),
        ("welcomed", "app.ciel.haze:welcome-complete:v1", "yes"),
    ];
    for (ours, theirs, yes) in flags {
        if let Some(value) = text(theirs) {
            // 2.x's live background is on unless it says "off".
            let on = if ours == "liveBackground" {
                value != "off"
            } else {
                value == yes
            };
            look.insert(ours.into(), json!(on));
        }
    }
    if !look.is_empty() {
        out.push(("look", Value::Object(look)));
    }
    let mut player = parsed(local, "ciel:player")
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}));
    if let Some(level) = text("ciel:karaoke-level").and_then(|level| level.parse::<f64>().ok()) {
        player["karaokeLevel"] = json!(level);
    }
    if let Some(sleep) = parsed(local, "ciel:sleep-timer") {
        if let Some(fade) = sleep["fadeOut"].as_bool() {
            player["sleepFadeOut"] = json!(fade);
        }
        if let Some(minutes) = sleep["customMinutes"].as_u64() {
            player["sleepMinutes"] = json!(minutes);
        }
    }
    if player.as_object().is_some_and(|player| !player.is_empty()) {
        out.push(("player", player));
    }
    let same = [
        ("lyrics", "ciel:lyrics"),
        ("radioStations", "app.ciel.haze:radio-stations:v1"),
        ("audioLab", "app.ciel.haze:audio-lab:v1"),
        ("downloads", "ciel:downloads"),
    ];
    for (ours, theirs) in same {
        if let Some(value) = parsed(local, theirs) {
            out.push((ours, value));
        }
    }
    // Kept by zustand as {state, version}.
    for (ours, theirs) in [("apple", "ciel:apple"), ("discord", "ciel:discord")] {
        if let Some(state) = parsed(local, theirs)
            .map(|kept| kept["state"].clone())
            .filter(Value::is_object)
        {
            out.push((ours, state));
        }
    }
    let as_text = [
        ("ciel:automix-memory-warning", "ciel:automix-memory-warning"),
        ("presenceId", "ciel:presence-id"),
        ("partyDeviceId", "ciel:deviceId"),
    ];
    for (ours, theirs) in as_text {
        if let Some(value) = text(theirs) {
            out.push((ours, json!(value)));
        }
    }
    out
}

/// Whether 2.x was used here: its browser storage is in the profile.
pub fn used_two(profile: &Path) -> bool {
    profile.join("Local Storage").is_dir()
}

pub fn export_file(profile: &Path) -> PathBuf {
    profile.join(FOLDER).join("migration.json")
}

/// Carries in an export not carried in before. None when there is none to read.
pub fn import(profile: &Path, store: &mut Store, music: &Path) -> Result<Option<Carried>> {
    let Ok(text) = fs::read_to_string(export_file(profile)) else {
        return Ok(None);
    };
    let export: Export = serde_json::from_str(&text).context("2.x's export can't be read")?;
    if store.settings.get(DONE).and_then(Value::as_i64) == Some(export.exported_at) {
        return Ok(None);
    }
    let mut carried = Carried::default();
    for (key, value) in settings(&export.local_storage) {
        if store.settings.get(key).is_none() {
            store.settings.set(key, value);
            carried.settings += 1;
        }
    }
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
        let mut local = store
            .settings
            .get("localMusic")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let folder = json!(music.join(LOCAL_FOLDER).to_string_lossy());
        let folders = local["folders"].as_array().cloned().unwrap_or_default();
        if !folders.contains(&folder) {
            local["folders"] = json!([folders, vec![folder]].concat());
            store.settings.set("localMusic", local);
        }
    }
    store.settings.set(DONE, json!(export.exported_at));
    store.save()?;
    Ok(Some(carried))
}

/// Copies the songs 2.x kept inside itself to a folder Local Music reads.
fn copy_songs(from: &Path, songs: &[LocalSong], to: &Path) -> Result<usize> {
    let mut copied = 0;
    for song in songs {
        let source = from.join(&song.file);
        // The name is 2.x's, so it can't climb out of the folder.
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
