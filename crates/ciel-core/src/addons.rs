//! Add-ons: servers the user adds, which search for and play songs. Each answers
//! `/manifest.json`, `/search?q=` and `/stream/{id}` with JSON. Ciel ships with none.
//!
//! shortcut: song files are requested without Ciel's headers. Add them if a server needs
//! them.

use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
    time::Duration,
};

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ureq::Agent;
use url::Url;

use crate::model::{Named, Track};

mod fetch;
mod file;
mod format;
mod health;
mod manifest;
mod takeover;
pub mod verify;

pub use fetch::{RELAY, Relay, relayed_by};
pub use file::File;
pub use file::File as CopyFile;
pub use format::Format;
pub use health::{Checked, Health};
pub use takeover::{Choices, Found};

/// A song id is this, the add-on's id, `::`, and the add-on's own id for it.
pub const MARK: &str = "src:";
/// An add-on may take half a minute before it answers at all.
const PATIENCE: Duration = Duration::from_secs(45);
/// A word most catalogues have, to try a server that doesn't describe itself.
const COMMON: &str = "music";

/// In version 2's saved format.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Addon {
    pub id: String,
    #[serde(default)]
    pub label: String,
    /// May contain a private token, so it is stored encrypted and never shown in full.
    pub base_url: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Fields version 2 saves that this app does not use.
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

fn yes() -> bool {
    true
}

impl Addon {
    pub fn host(&self) -> String {
        let address = Url::parse(&self.base_url).ok();
        let host = address.as_ref().and_then(Url::host_str);
        host.unwrap_or("Addon").to_owned()
    }

    pub fn name(&self) -> String {
        match self.label.trim() {
            "" => self.host(),
            name => name.to_owned(),
        }
    }
}

/// The add-on and its own name for a song with such an id.
pub fn parts(id: &str) -> Option<(&str, &str)> {
    id.strip_prefix(MARK)?.split_once("::")
}

pub struct Addons {
    agent: Agent,
    /// Ciel's device verification, for servers that require it.
    pub verify: verify::Verify,
    /// The headers every request to a server carries, by address.
    settings: Mutex<HashMap<String, Vec<(String, String)>>>,
    /// Songs whose search result already said where they are.
    places: Mutex<HashMap<String, String>>,
}

impl Default for Addons {
    fn default() -> Self {
        let agent = Agent::config_builder()
            .user_agent(concat!("Ciel/v", env!("CARGO_PKG_VERSION"), " (desktop)"))
            .timeout_global(Some(PATIENCE))
            .http_status_as_error(false);
        Self {
            agent: agent.build().into(),
            verify: verify::Verify::default(),
            settings: Mutex::default(),
            places: Mutex::default(),
        }
    }
}

impl Addons {
    /// Finds out what is at an address somebody typed.
    pub fn identify(&self, typed: &str) -> Result<Addon> {
        let base = tidy(typed)?;
        let addon = |label: String| Addon {
            id: format!("{:016x}", fastrand::u64(..)),
            label,
            base_url: base.to_string(),
            enabled: true,
            other: Map::new(),
        };
        let problem = match self.ask(&address(&base, &["manifest.json"], &[])) {
            Ok(manifest) => {
                let word = |key: &str| text(&manifest[key]);
                let does = manifest["resources"].as_array();
                let searches = does.is_none_or(|all| {
                    all.is_empty()
                        || all
                            .iter()
                            .any(|one| text(one).eq_ignore_ascii_case("search"))
                });
                match (word("name"), word("id")) {
                    (_, id) if id.is_empty() => anyhow!("That address isn’t an addon’s"),
                    _ if !searches => bail!("This addon can’t search, which Ciel needs"),
                    (name, id) if name.is_empty() => return Ok(addon(id)),
                    (name, _) => return Ok(addon(name)),
                }
            }
            Err(problem) => problem,
        };
        // Some servers do not describe themselves but still work.
        let tried = self.ask(&address(&base, &["search"], &[("q", COMMON)]));
        match tried.is_ok_and(|answer| answer["tracks"].is_array()) {
            true => Ok(addon(String::new())),
            false => Err(problem),
        }
    }

    pub fn search(&self, addon: &Addon, words: &str) -> Result<Vec<Track>> {
        let rows = self.rows(addon, words)?;
        Ok(rows.iter().filter_map(|row| track(addon, row)).collect())
    }

    /// The raw answer to a search. Rows that include a sound address are remembered.
    fn rows(&self, addon: &Addon, words: &str) -> Result<Vec<Value>> {
        let base = tidy(&addon.base_url)?;
        let settings = self.params(addon, &base);
        let mut asked: Vec<_> = settings.iter().map(|(a, b)| (&**a, &**b)).collect();
        asked.push(("q", words));
        let mut answer = self.ask(&address(&base, &["search"], &asked))?;
        let Value::Array(rows) = answer["tracks"].take() else {
            bail!("The addon sent something unreadable");
        };
        let mut places = self.places.lock().unwrap_or_else(PoisonError::into_inner);
        for row in &rows {
            if let (Some(song), Some(place)) = (track(addon, row), filled(&row["streamURL"])) {
                places.insert(song.video_id, place);
            }
        }
        drop(places);
        Ok(rows)
    }

    /// The sound for a song from [`Addons::search`].
    pub fn open(&self, addon: &Addon, id: &str) -> Result<File> {
        let (mut file, _) = self.stream(addon, id)?;
        file.ready()?;
        Ok(file)
    }

    /// The same, plus what the add-on says about its quality.
    fn stream(&self, addon: &Addon, id: &str) -> Result<(File, Format)> {
        let (_, own) = parts(id).context("not an addon’s song")?;
        let base = tidy(&addon.base_url)?;
        let settings = self.params(addon, &base);
        let asked: Vec<_> = settings.iter().map(|(a, b)| (&**a, &**b)).collect();
        let found = self
            .ask(&address(&base, &["stream", own], &asked))
            .and_then(|answer| {
                let place = place(&answer)?;
                let format = Format::read(&answer, &place);
                let pieces = manifest::kind(&answer, &place);
                Ok((place, format, pieces))
            });
        let places = self.places.lock().unwrap_or_else(PoisonError::into_inner);
        let known = places.get(id).cloned();
        drop(places);
        let (place, format, pieces) = found.or_else(|why| {
            let place = known.ok_or(why)?;
            let format = Format::read(&Value::Null, &place);
            let pieces = manifest::kind(&Value::Null, &place);
            Ok::<_, anyhow::Error>((place, format, pieces))
        })?;
        let file = match pieces {
            Some(kind) => File::in_pieces(self.agent.clone(), place, kind),
            None => File::open(self.agent.clone(), place)?,
        };
        Ok((file, format))
    }

    /// The add-on's settings, with the quality picked for it.
    fn params(&self, addon: &Addon, base: &Url) -> Vec<(String, String)> {
        let mut settings = self.settings(base);
        if let Some(picked) = addon.other.get("pickedQuality").and_then(Value::as_str) {
            settings.retain(|(key, _)| key != "quality");
            settings.push(("quality".into(), picked.into()));
        }
        settings
    }

    /// The add-on's own defaults, and its best quality.
    fn settings(&self, base: &Url) -> Vec<(String, String)> {
        let lock = || self.settings.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = lock().get(base.as_str()) {
            return known.clone();
        }
        // A server that cannot describe itself right now may still be able to search.
        let manifest = self.ask(&address(base, &["manifest.json"], &[]));
        let settings = defaults(manifest.as_ref().unwrap_or(&Value::Null));
        if manifest.is_ok() {
            lock().insert(base.to_string(), settings.clone());
        }
        settings
    }
}

/// The add-on's base address, given that or its manifest's address.
fn tidy(typed: &str) -> Result<Url> {
    let typed = Url::parse(typed.trim()).ok();
    let mut url = typed
        .filter(|url| matches!(url.scheme(), "https" | "http"))
        .context("That isn’t a web address")?;
    url.set_fragment(None);
    let path = url.path().trim_end_matches('/');
    let (before, last) = path.rsplit_once('/').unwrap_or(("", path));
    let path = match last.to_lowercase().ends_with(".json") {
        true => before.trim_end_matches('/'),
        false => path,
    }
    .to_owned();
    url.set_path(&path);
    Ok(url)
}

/// The song id is a single path segment, so it cannot change the request. Any query
/// already in the address is kept, since some add-ons rely on it.
fn address(base: &Url, path: &[&str], asked: &[(&str, &str)]) -> Url {
    let mut url = base.clone();
    if let Ok(mut parts) = url.path_segments_mut() {
        parts.pop_if_empty().extend(path);
    }
    let own: Vec<_> = base.query_pairs().into_owned().collect();
    let own = own
        .iter()
        .filter(|(key, _)| asked.iter().all(|(k, _)| k != key));
    let own: Vec<_> = own.map(|(key, value)| (&**key, &**value)).collect();
    url.set_query(None);
    if !own.is_empty() || !asked.is_empty() {
        url.query_pairs_mut().extend_pairs(own).extend_pairs(asked);
    }
    url
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.trim().to_owned(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        _ => String::new(),
    }
}

fn filled(value: &Value) -> Option<String> {
    Some(text(value)).filter(|text| !text.is_empty())
}

fn defaults(manifest: &Value) -> Vec<(String, String)> {
    let all = manifest["settings"].as_array().into_iter().flatten();
    let mut quality = None;
    let mut settings = Vec::new();
    for setting in all {
        let key = text(&setting["key"]);
        if key == "quality" {
            quality = filled(&setting["options"][0]["value"]).or(filled(&setting["default"]));
        } else if let Some(value) = filled(&setting["default"]).filter(|_| !key.is_empty()) {
            settings.push((key, value));
        }
    }
    settings.push(("quality".into(), quality.unwrap_or("LOSSLESS".into())));
    settings
}

fn track(addon: &Addon, row: &Value) -> Option<Track> {
    let own = filled(&row["id"])?;
    let named = |name: String| Named { name, id: None };
    Some(Track {
        video_id: format!("{MARK}{}::{own}", addon.id),
        title: filled(&row["title"])?,
        artists: vec![named(
            filled(&row["artist"]).unwrap_or_else(|| addon.name()),
        )],
        album: filled(&row["album"]).map(named),
        duration_sec: text(&row["duration"]).parse().ok().filter(|s| *s > 0.0),
        thumbnail: filled(&row["artworkURL"]).or(filled(&row["albumArtworkURL"])),
        ..Track::default()
    })
}

/// Where the sound is, or the list of its pieces.
fn place(answer: &Value) -> Result<String> {
    let Some(url) = filled(&answer["url"]) else {
        let why = filled(&answer["error"]);
        bail!(why.unwrap_or("The addon doesn’t have this song’s sound".into()));
    };
    let locked = text(&answer["encrypted"]).to_lowercase();
    if !matches!(&*locked, "" | "false" | "none") {
        bail!("This song is locked by its owner");
    }
    let web = Url::parse(&url).is_ok_and(|url| {
        // The list of pieces may be written inside the address itself.
        matches!(url.scheme(), "https" | "http")
            || url.scheme() == "data" && manifest::kind(answer, url.as_str()).is_some()
    });
    web.then_some(url)
        .context("The addon sent something unreadable")
}

#[cfg(test)]
mod tests;
