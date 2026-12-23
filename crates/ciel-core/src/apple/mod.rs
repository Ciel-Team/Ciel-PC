//! Apple Music's public catalogue: the moving covers on album pages, and the picture,
//! title and colours at the top of artist pages. No sign-in is needed.

mod artist;
mod motion;

use std::{
    sync::{LazyLock, Mutex, PoisonError},
    time::Duration,
};

use anyhow::{Context, Result};
use regex::Regex;
use serde_json::Value;
use ureq::Agent;
use url::Url;

pub use artist::{ArtistArt, plain as name_key};
pub use motion::{Motion, Quality};
use motion::{Wanted, variants};

use crate::youtube::USER_AGENT;

const SITE: &str = "https://music.apple.com";
const CATALOGUE: &str = "https://amp-api.music.apple.com/v1/catalog";
const PATIENCE: Duration = Duration::from_secs(60);
/// The longest clips are under half of this.
const MOST: u64 = 128 << 20;

static SCRIPT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"/assets/index~[^"]+\.js"#).expect("it is fixed"));
static KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"eyJ[A-Za-z0-9_-]+\.eyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+").expect("it is fixed")
});

pub struct Apple {
    agent: Agent,
    /// Apple's catalogue differs by country.
    country: String,
    /// What Apple's web player uses to show its catalogue; the same for every visitor.
    key: Mutex<Option<String>>,
}

impl Apple {
    pub fn new(country: &str) -> Self {
        let agent = Agent::config_builder().user_agent(USER_AGENT);
        Self {
            agent: agent.timeout_global(Some(PATIENCE)).build().into(),
            country: country.to_lowercase(),
            key: Mutex::default(),
        }
    }

    /// The moving cover of a song's album, if Apple has one and it is surely this song's.
    pub fn song_motion(&self, title: &str, artist: &str, album: &str) -> Result<Option<Motion>> {
        let wanted = Wanted {
            title,
            artist,
            album,
        };
        let asked = [
            ("term", &*wanted.term()),
            ("types", "songs"),
            ("limit", "10"),
            ("extend", "editorialVideo"),
            ("include", "albums"),
        ];
        let reply = self.catalogue("search", &asked)?;
        for song in wanted.ranked(&reply["results"]["songs"]["data"], false) {
            let about = &song["attributes"];
            // Some answers include it already, which saves asking for the album.
            if let Some(motion) = Motion::read(&about["editorialVideo"])
                && wanted.is(about, &about["albumName"])
            {
                return Ok(Some(motion));
            }
            let Some(id) = motion::album_id(song) else {
                continue;
            };
            let asked = [("extend", "editorialVideo")];
            let album = self.catalogue(&format!("albums/{id}"), &asked)?;
            let album = &album["data"][0]["attributes"];
            if let Some(motion) = Motion::read(&album["editorialVideo"])
                && !motion::is_compilation(&album["name"])
                && wanted.is(about, &album["name"])
            {
                return Ok(Some(motion));
            }
        }
        Ok(None)
    }

    pub fn album_motion(&self, album: &str, artist: &str) -> Result<Option<Motion>> {
        let wanted = Wanted {
            title: album,
            artist,
            album,
        };
        let asked = [
            ("term", &*wanted.term()),
            ("types", "albums"),
            ("limit", "10"),
            ("extend", "editorialVideo"),
        ];
        let reply = self.catalogue("search", &asked)?;
        let found = wanted.ranked(&reply["results"]["albums"]["data"], true);
        Ok(found.into_iter().find_map(|album| {
            let about = &album["attributes"];
            Motion::read(&about["editorialVideo"]).filter(|_| wanted.is(about, &about["name"]))
        }))
    }

    /// What Apple shows at the top of the page of the artist with exactly this name.
    pub fn artist(&self, name: &str) -> Result<Option<ArtistArt>> {
        let key = artist::plain(name);
        if key.is_empty() {
            return Ok(None);
        }
        let asked = [("term", name), ("entity", "musicArtist"), ("limit", "5")];
        let address = Url::parse_with_params("https://itunes.apple.com/search", asked)?;
        let found: Value = serde_json::from_str(&self.text(address.as_str())?)?;
        let mut hits = found["results"].as_array().into_iter().flatten();
        let hit =
            hits.find(|hit| hit["artistName"].as_str().map(artist::plain) == Some(key.clone()));
        let Some(id) = hit.and_then(|hit| hit["artistId"].as_u64()) else {
            return Ok(None);
        };
        let page = self.text(&format!("{SITE}/{}/artist/{id}", self.country));
        let page = page.ok().and_then(|page| ArtistArt::of_page(&page));
        if page.as_ref().is_some_and(|art| art.motion.is_some()) {
            return Ok(page);
        }
        // The catalogue has what the page leaves out.
        let asked = [("extend", "editorialArtwork,editorialVideo")];
        let more = self.catalogue(&format!("artists/{id}"), &asked);
        let more = more.ok().and_then(|reply| ArtistArt::of_catalogue(&reply));
        Ok(match (page, more) {
            (Some(page), Some(more)) => Some(page.with(more)),
            (page, more) => page.or(more),
        })
    }

    /// A moving cover as Apple stores it: one fragmented MP4.
    pub fn clip(&self, motion: &Motion, quality: Quality) -> Result<Vec<u8>> {
        let first = self.read_clip(&motion.url, quality);
        match &motion.spare {
            Some(spare) if first.is_err() => self.read_clip(spare, quality),
            _ => first,
        }
    }

    fn read_clip(&self, list: &str, quality: Quality) -> Result<Vec<u8>> {
        let sizes = variants(list, &self.text(list)?)?;
        let chosen = quality.choose(&sizes).context("no size Windows can play")?;
        let file = motion::file(&chosen.url, &self.text(&chosen.url)?)?;
        let mut answer = self.agent.get(&file).call()?;
        Ok(answer.body_mut().with_config().limit(MOST).read_to_vec()?)
    }

    fn text(&self, url: &str) -> Result<String> {
        Ok(self.agent.get(url).call()?.body_mut().read_to_string()?)
    }

    fn catalogue(&self, path: &str, asked: &[(&str, &str)]) -> Result<Value> {
        let address = format!("{CATALOGUE}/{}/{path}", self.country);
        let address = Url::parse_with_params(&address, asked)?;
        let request = self.agent.get(address.as_str()).header("Origin", SITE);
        let request = request.header("Authorization", format!("Bearer {}", self.key()?));
        Ok(request.call()?.body_mut().read_json()?)
    }

    fn key(&self) -> Result<String> {
        let mut key = self.key.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(key) = &*key {
            return Ok(key.clone());
        }
        let page = self.text(&format!("{SITE}/us/new"))?;
        let script = SCRIPT.find(&page).context("Apple Music has changed")?;
        let script = self.text(&format!("{SITE}{}", script.as_str()))?;
        let found = KEY.find(&script).context("Apple Music has changed")?;
        Ok(key.insert(found.as_str().to_owned()).clone())
    }
}
