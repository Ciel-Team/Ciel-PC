//! Add-ons: servers the person adds themselves, which search and play songs. Each answers
//! `/manifest.json`, `/search?q=` and `/stream/{id}` with JSON. Ciel comes with none.
//!
//! shortcut: songs sent in pieces (HLS, DASH) don't play, and add-ons that ask for Ciel's
//! verification are refused. Build either once somebody's own server needs it.

use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
    time::Duration,
};

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ureq::{Agent, http::Response};
use url::Url;

use crate::model::{Named, Track};

/// A song's id is this, its add-on's id, `::`, and what the add-on calls it.
pub const MARK: &str = "src:";
/// An add-on may take half a minute before it answers at all.
const PATIENCE: Duration = Duration::from_secs(45);
/// A word most catalogues have, to try a server that doesn't describe itself.
const COMMON: &str = "music";

/// As 2.x saves it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Addon {
    pub id: String,
    #[serde(default)]
    pub label: String,
    /// May hold a private token, so it is saved sealed and never shown whole.
    pub base_url: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// What 2.x knows and this doesn't use.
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
    /// What every question to a server carries, by its address.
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
        // Some servers don't describe themselves, but still answer.
        let tried = self.ask(&address(&base, &["search"], &[("q", COMMON)]));
        match tried.is_ok_and(|answer| answer["tracks"].is_array()) {
            true => Ok(addon(String::new())),
            false => Err(problem),
        }
    }

    pub fn search(&self, addon: &Addon, words: &str) -> Result<Vec<Track>> {
        let base = tidy(&addon.base_url)?;
        let settings = self.settings(&base);
        let mut asked: Vec<_> = settings.iter().map(|(a, b)| (&**a, &**b)).collect();
        asked.push(("q", words));
        let answer = self.ask(&address(&base, &["search"], &asked))?;
        let rows = answer["tracks"].as_array();
        let rows = rows.context("The addon sent something unreadable")?;
        let mut places = self.places.lock().unwrap_or_else(PoisonError::into_inner);
        let songs = rows.iter().filter_map(|row| {
            let song = track(addon, row)?;
            if let Some(place) = filled(&row["streamURL"]) {
                places.insert(song.video_id.clone(), place);
            }
            Some(song)
        });
        Ok(songs.collect())
    }

    /// The sound of a song from [`Addons::search`].
    pub fn open(&self, addon: &Addon, id: &str) -> Result<File> {
        let (_, own) = parts(id).context("not an addon’s song")?;
        let base = tidy(&addon.base_url)?;
        let settings = self.settings(&base);
        let asked: Vec<_> = settings.iter().map(|(a, b)| (&**a, &**b)).collect();
        let found = self
            .ask(&address(&base, &["stream", own], &asked))
            .and_then(|answer| place(&answer));
        let places = self.places.lock().unwrap_or_else(PoisonError::into_inner);
        let known = places.get(id).cloned();
        drop(places);
        File::open(self.agent.clone(), found.or_else(|why| known.ok_or(why))?)
    }

    /// The add-on's own defaults, and its best quality.
    fn settings(&self, base: &Url) -> Vec<(String, String)> {
        let lock = || self.settings.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = lock().get(base.as_str()) {
            return known.clone();
        }
        // A server that can't describe itself right now may still search.
        let manifest = self.ask(&address(base, &["manifest.json"], &[]));
        let settings = defaults(manifest.as_ref().unwrap_or(&Value::Null));
        if manifest.is_ok() {
            lock().insert(base.to_string(), settings.clone());
        }
        settings
    }

    /// Problems never name the address, which may hold a token.
    fn ask(&self, address: &Url) -> Result<Value> {
        let asked = self
            .agent
            .get(address.as_str())
            .header("Accept", "application/json")
            .call();
        let refused = asked.as_ref().map_or(true, |a| {
            matches!(a.status().as_u16(), 401 | 403 | 429 | 500..)
        });
        // What the server won't answer here, a connected phone with the same addon may fetch.
        if refused
            && let Some((200..=299, body)) = RELAY.get().and_then(|relay| relay(address.as_str()))
        {
            return serde_json::from_str(&body)
                .map_err(|_| anyhow!("The addon sent something unreadable"));
        }
        let mut answer = asked.map_err(|_| anyhow!("The addon didn’t answer"))?;
        match answer.status().as_u16() {
            200..=299 => answer
                .body_mut()
                .read_json()
                .map_err(|_| anyhow!("The addon sent something unreadable")),
            401 | 403 => bail!("This addon asks for a sign-in, which Ciel can’t give it"),
            404 => bail!("The addon has nothing at that address"),
            429 => bail!("The addon is busy. Try again in a moment"),
            status => bail!("The addon answered with error {status}"),
        }
    }
}

/// Fetches an addon address through a connected phone: its status and body, if one could.
pub type Relay = Box<dyn Fn(&str) -> Option<(u16, String)> + Send + Sync>;
pub static RELAY: std::sync::OnceLock<Relay> = std::sync::OnceLock::new();

/// Only an address of the phone's own addon goes to it (`matchesAddonRelayUrl`).
pub fn relayed_by(address: &str, base: &str) -> bool {
    let (Ok(url), Ok(root)) = (Url::parse(address), Url::parse(base)) else {
        return false;
    };
    if url.scheme() != "https"
        || url.origin() != root.origin()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return false;
    }
    let pairs: Vec<(String, String)> = url.query_pairs().into_owned().collect();
    if !root
        .query_pairs()
        .into_owned()
        .all(|pair| pairs.contains(&pair))
    {
        return false;
    }
    let prefix = root.path().trim_end_matches('/');
    let Some(rest) = url
        .path()
        .strip_prefix(prefix)
        .and_then(|r| r.strip_prefix('/'))
    else {
        return false;
    };
    rest == "manifest.json"
        || rest == "search"
        || rest
            .strip_prefix("stream/")
            .is_some_and(|id| !id.is_empty() && !id.contains('/'))
}

/// A song's file on somebody's server, read a stretch at a time.
pub struct File {
    agent: Agent,
    address: String,
    pub bytes: u64,
}

impl File {
    fn open(agent: Agent, address: String) -> Result<Self> {
        let bytes = 0;
        let mut file = Self {
            agent,
            address,
            bytes,
        };
        let answer = file.fetch(0, 1)?;
        let range = answer.headers().get("Content-Range");
        let whole = range.and_then(|range| range.to_str().ok()?.rsplit('/').next()?.parse().ok());
        file.bytes = whole.context("The addon didn’t say how long the song is")?;
        Ok(file)
    }

    /// The bytes from one place up to, but not including, another.
    pub fn read(&self, from: u64, to: u64) -> Result<Vec<u8>> {
        let mut answer = self.fetch(from, to)?;
        let body = answer.body_mut().with_config().limit(to - from);
        body.read_to_vec()
            .map_err(|_| anyhow!("The song stopped arriving"))
    }

    fn fetch(&self, from: u64, to: u64) -> Result<Response<ureq::Body>> {
        let request = self.agent.get(&self.address);
        let range = format!("bytes={from}-{}", to.saturating_sub(1));
        let answer = request.header("Range", range).call();
        let answer = answer.map_err(|_| anyhow!("The song’s server didn’t answer"))?;
        match answer.status().as_u16() {
            206 => Ok(answer),
            200 => bail!("The song’s server only sends whole files"),
            status => bail!("The song’s server answered with error {status}"),
        }
    }
}

/// The add-on's own address, from that or the address of its manifest.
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

/// A song's name is one part of the path, so it can't change what is asked. What the
/// address already carries stays, since that is how some add-ons are set up.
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

/// Where the sound is, if it is one plain file.
fn place(answer: &Value) -> Result<String> {
    let Some(url) = filled(&answer["url"]) else {
        let why = filled(&answer["error"]);
        bail!(why.unwrap_or("The addon doesn’t have this song’s sound".into()));
    };
    let locked = text(&answer["encrypted"]).to_lowercase();
    if !matches!(&*locked, "" | "false" | "none") {
        bail!("This song is locked by its owner");
    }
    let kinds = ["manifest", "mediaType", "format"].map(|key| text(&answer[key]).to_lowercase());
    let pieces = ["hls", "m3u8", "mpegurl", "dash", "mpd"];
    if kinds
        .iter()
        .any(|kind| pieces.iter().any(|piece| kind.contains(piece)))
    {
        bail!("The addon sends this song in pieces, which Ciel can’t play yet");
    }
    let web = Url::parse(&url).is_ok_and(|url| matches!(url.scheme(), "https" | "http"));
    web.then_some(url)
        .context("The addon sent something unreadable")
}

#[cfg(test)]
mod tests;
