//! Ciel's backup file, in the same JSON format as the phone app, so either can read the
//! other's: listening history by month, and settings. Desktop settings are stored as
//! `desktop.<file>.<key>`, which the phone keeps but does not use. Sign-ins are never
//! included.

pub mod drive;
pub mod players;

use std::{
    collections::{BTreeMap, HashMap},
    io::Read,
};

use anyhow::{Context, Result, bail, ensure};
use chrono::{Datelike, Local, TimeZone, Timelike};
use serde_json::{Map, Value, json};

use crate::replay::Session;

const SCHEMA: i64 = 1;
/// Backups the phone reads: Ciel's, and the apps Ciel grew out of.
const APPS: [&str; 7] = [
    "ciel",
    "daze",
    "aveu",
    "bitchord",
    "nuvx",
    "convx",
    "metrolist",
];
/// Never in a backup: a key with any of these in its name, at any depth.
const SECRET: [&str; 6] = ["token", "secret", "cookie", "password", "auth", "session"];
const PREFIX: &str = "desktop.";
/// The ids that identify this computer to the Ciel server and Listen Together. Another
/// computer that copied them would pass for this one.
const THIS_COMPUTER: [&str; 3] = ["presenceId", "partyDeviceId", "driveDevice"];

/// `ciel-backup-2026-12-21.json`, as the phone names it.
pub fn suggested_name() -> String {
    format!("ciel-backup-{}.json", Local::now().format("%Y-%m-%d"))
}

/// The backup: `files` are the desktop's settings files by name, each a JSON object.
pub fn write(version: &str, files: &[(&str, &Value)], sessions: &[Session]) -> Value {
    let mut settings = Map::new();
    for (file, values) in files {
        let own = values.as_object().into_iter().flatten();
        for (key, value) in own.filter(|(key, _)| !THIS_COMPUTER.contains(&key.as_str())) {
            if let Some(value) = without_secrets(key, value) {
                let text = json!({ "type": "string", "value": value.to_string() });
                settings.insert(format!("{PREFIX}{file}.{key}"), text);
            }
        }
    }
    json!({
        "app": "ciel",
        "version": SCHEMA,
        "versionName": version,
        "exportedAt": chrono::Utc::now().to_rfc3339(),
        "settings": settings,
        "listening": months(sessions),
    })
}

/// What a backup holds for the desktop.
#[derive(Debug, Default)]
pub struct Restored {
    pub sessions: Vec<Session>,
    /// Desktop settings, by file and then key.
    pub settings: HashMap<String, Map<String, Value>>,
    /// How many of the phone's own settings were passed over.
    pub phone_settings: usize,
}

/// Reads a backup from the phone or the desktop, gzipped or not.
pub fn read(bytes: &[u8]) -> Result<Restored> {
    let mut text = Vec::new();
    let bytes = if bytes.starts_with(&[0x1f, 0x8b]) {
        flate2::read::GzDecoder::new(bytes).read_to_end(&mut text)?;
        &text[..]
    } else {
        bytes
    };
    let root: Value =
        serde_json::from_slice(bytes).context("that doesn’t look like a Ciel backup")?;
    let app = root["app"].as_str().map(str::to_lowercase);
    ensure!(
        app.is_none_or(|app| APPS.contains(&app.as_str())),
        "that backup is from another app"
    );
    ensure!(
        root["version"].as_i64().unwrap_or(0) <= SCHEMA,
        "that backup was written by a newer Ciel"
    );
    let months = root
        .get("listening")
        .or_else(|| root.get("replay"))
        .and_then(Value::as_array);
    if months.is_none() && !root["settings"].is_object() {
        bail!("that doesn’t look like a Ciel backup");
    }
    let mut read = Restored::default();
    for month in months.into_iter().flatten() {
        let heard = month["history"].as_array().into_iter().flatten();
        read.sessions.extend(heard.filter_map(session));
    }
    for (key, value) in root["settings"].as_object().into_iter().flatten() {
        let desktop = key.strip_prefix(PREFIX).and_then(|key| key.split_once('.'));
        let parsed = value["value"]
            .as_str()
            .and_then(|text| serde_json::from_str(text).ok());
        match (desktop, parsed) {
            // Backups written before these ids were left out still hold them.
            (Some((_, key)), Some(_)) if THIS_COMPUTER.contains(&key) => {}
            (Some((file, key)), Some(value)) => {
                let file = read.settings.entry(file.to_owned()).or_default();
                file.insert(key.to_owned(), value);
            }
            _ => read.phone_settings += 1,
        }
    }
    Ok(read)
}

/// A setting with any secret inside it taken out, or none when it is one.
fn without_secrets(key: &str, value: &Value) -> Option<Value> {
    let key = key.to_lowercase();
    if SECRET.iter().any(|word| key.contains(word)) {
        return None;
    }
    Some(match value {
        Value::Object(inner) => {
            let kept = inner.iter().filter_map(|(key, value)| {
                without_secrets(key, value).map(|value| (key.clone(), value))
            });
            Value::Object(kept.collect())
        }
        other => other.clone(),
    })
}

/// A phone's `ListeningEntry` as a Replay session.
fn session(entry: &Value) -> Option<Session> {
    let text = |key: &str| entry[key].as_str().map(str::to_owned);
    Some(Session {
        id: text("id")?,
        video_id: text("trackId")?,
        title: text("title").unwrap_or_default(),
        artist: text("artist").unwrap_or_default(),
        artist_id: text("artistId"),
        album: text("album"),
        album_id: text("albumId"),
        artwork: text("art"),
        duration_sec: 0.0,
        started_at: entry["startedAt"].as_i64()?,
        listened_ms: entry["listenedMs"].as_u64().unwrap_or(0),
        counted: entry["countedAsPlay"].as_bool().unwrap_or(false),
    })
}

/// One `StoredBucket` a month, with the sums the phone shows from as well as each play.
fn months(sessions: &[Session]) -> Vec<Value> {
    let mut by_month: BTreeMap<String, Vec<&Session>> = BTreeMap::new();
    for session in sessions.iter().filter(|s| s.listened_ms > 0) {
        if let Some(at) = Local.timestamp_millis_opt(session.started_at).single() {
            let month = format!("{:04}-{:02}", at.year(), at.month());
            by_month.entry(month).or_default().push(session);
        }
    }
    by_month
        .into_iter()
        .map(|(month, heard)| bucket(&month, &heard))
        .collect()
}

fn bucket(month: &str, heard: &[&Session]) -> Value {
    let (mut tracks, mut artists, mut albums) = (Sums::default(), Sums::default(), Sums::default());
    let (mut hours, mut days) = ([0u64; 24], BTreeMap::<u32, u64>::new());
    let mut history = Vec::new();
    for s in heard {
        let plays = u64::from(s.counted);
        let track = tracks.add(&s.video_id, s.listened_ms, plays, || {
            json!({ "id": s.video_id, "title": s.title, "artist": s.artist, "album": s.album,
                "albumId": s.album_id, "artistId": s.artist_id, "art": s.artwork })
        });
        track["last"] = json!(track["last"].as_i64().unwrap_or(0).max(s.started_at));
        let artist = s.artist.split(", ").next().unwrap_or_default();
        if !artist.is_empty() {
            artists.add(&artist.to_lowercase(), s.listened_ms, plays, || {
                json!({ "name": artist, "id": s.artist_id, "art": s.artwork, "key": artist.to_lowercase() })
            });
        }
        if let Some(album) = s.album.as_deref().filter(|album| !album.is_empty()) {
            let key = s
                .album_id
                .clone()
                .unwrap_or_else(|| format!("{album}|{artist}").to_lowercase());
            albums.add(&key, s.listened_ms, plays, || {
                json!({ "name": album, "sub": artist, "id": s.album_id, "art": s.artwork, "key": key })
            });
        }
        if let Some(at) = Local.timestamp_millis_opt(s.started_at).single() {
            hours[at.hour() as usize] += s.listened_ms;
            *days.entry(at.day()).or_default() += s.listened_ms;
        }
        history.push(json!({
            "id": s.id, "trackId": s.video_id, "title": s.title, "artist": s.artist,
            "album": s.album, "albumId": s.album_id, "artistId": s.artist_id, "art": s.artwork,
            "startedAt": s.started_at, "listenedMs": s.listened_ms, "countedAsPlay": s.counted,
        }));
    }
    json!({
        "version": 1,
        "month": month,
        "tracks": tracks.0.into_values().collect::<Vec<_>>(),
        "artists": artists.0.into_values().collect::<Vec<_>>(),
        "albums": albums.0.into_values().collect::<Vec<_>>(),
        "hours": hours,
        "days": days,
        "history": history,
    })
}

/// Entries by key, each with its time and plays added up.
#[derive(Default)]
struct Sums(BTreeMap<String, Value>);

impl Sums {
    fn add(&mut self, key: &str, ms: u64, plays: u64, first: impl FnOnce() -> Value) -> &mut Value {
        let entry = self.0.entry(key.to_owned()).or_insert_with(|| {
            let mut entry = first();
            (entry["ms"], entry["plays"]) = (json!(0), json!(0));
            entry
        });
        entry["ms"] = json!(entry["ms"].as_u64().unwrap_or(0) + ms);
        entry["plays"] = json!(entry["plays"].as_u64().unwrap_or(0) + plays);
        entry
    }
}

#[cfg(test)]
mod tests;
