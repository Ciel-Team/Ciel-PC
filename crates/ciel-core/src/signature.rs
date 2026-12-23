//! Handwritten artist signatures, requested the same way version 2 did.

use std::time::Duration;

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

use crate::addons::Addons;

/// Ciel's own service, which requires Ciel's verification; a user's own service does not.
pub const DEFAULT: &str = "https://signature.ciel.party";
const AGENT: &str = "Ciel/1.0 (Desktop)";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub enabled: bool,
    pub api_url: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            api_url: DEFAULT.to_owned(),
        }
    }
}

impl Settings {
    pub const KEY: &str = "signature";

    pub fn from(saved: Option<&Value>) -> Self {
        let saved = saved.and_then(|value| serde_json::from_value(value.clone()).ok());
        let mut settings: Self = saved.unwrap_or_default();
        settings.api_url = tidy(&settings.api_url);
        settings
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Signature {
    pub image: String,
    /// Width over height.
    pub aspect: f64,
    pub svg: bool,
}

/// An address as it is kept; the service's own when there is none.
pub fn tidy(typed: &str) -> String {
    let url = typed.trim().trim_end_matches('/');
    let url: String = url.chars().take(500).collect();
    match url.is_empty() {
        true => DEFAULT.to_owned(),
        false => url,
    }
}

pub fn valid(base: &str) -> bool {
    base.starts_with("http://") || base.starts_with("https://")
}

/// Whether there is a signature service at the address.
pub fn healthy(addons: &Addons, base: &str) -> bool {
    valid(base) && get(addons, &format!("{base}/v1/health"), None).is_ok()
}

/// The artist's signature, if the service has one it can tell apart.
pub fn find(addons: &Addons, base: &str, artist: &str) -> Result<Option<Signature>> {
    let address = format!("{base}/v1/signatures");
    let body = get(addons, &address, Some(artist.trim()))?;
    let Ok(answer) = serde_json::from_slice::<Value>(&body) else {
        bail!("Signature API returned invalid JSON.");
    };
    if !answer["signatures"].is_array() && !answer["matches"].is_array() {
        bail!("Unexpected signature API response.");
    }
    Ok(best(&answer))
}

/// A signature's picture, for the ones that have to be cleaned up before they show.
pub fn picture(addons: &Addons, address: &str) -> Option<Vec<u8>> {
    get(addons, address, None).ok()
}

fn get(addons: &Addons, address: &str, artist: Option<&str>) -> Result<Vec<u8>> {
    let mut url = Url::parse(address)?;
    if let Some(artist) = artist {
        url.query_pairs_mut().append_pair("artist", artist);
    }
    let failed = "Signature API request failed.";
    if url.origin().ascii_serialization() == DEFAULT {
        return match addons.fetch(&url, true)? {
            (200..=299, body) => Ok(body.into_bytes()),
            _ => bail!(failed),
        };
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .user_agent(AGENT)
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into();
    let mut answer = agent.get(url.as_str()).call()?;
    Ok(answer.body_mut().read_to_vec()?)
}

/// Ranks results like the phone: licence, then SVG over PNG, then source, then a wide
/// shape, then the larger one. `matches` alone is not reliable.
fn best(answer: &Value) -> Option<Signature> {
    let mut best: Option<((u32, f64), Signature)> = None;
    for one in answer["signatures"].as_array()? {
        let asset = &one["asset"];
        let places = [
            &asset["url"],
            asset,
            &one["url"],
            &one["original_url"],
            &one["originalUrl"],
        ];
        let mut places = places.iter().filter_map(|place| place.as_str());
        let Some(image) = places.find(|place| place.starts_with("http")) else {
            continue;
        };
        let word = |value: &Value| value.as_str().unwrap_or_default().trim().to_lowercase();
        let mut format = word(&asset["format"]);
        if format.is_empty() {
            format = word(&one["format"]);
        }
        if format.is_empty() {
            let path = image.split('?').next().unwrap_or_default();
            let end = path.rsplit_once('.').map_or("", |(_, end)| end);
            format = end.to_lowercase();
        }
        let size = |key: &str| {
            let positive = |value: &Value| value.as_f64().filter(|n| *n > 0.0);
            positive(&one[key]).or_else(|| positive(&asset[key]))
        };
        let (aspect, area) = match (size("width"), size("height")) {
            (Some(width), Some(height)) => (width / height, width * height),
            _ => (2.5, 0.0),
        };
        let license = match &*word(&one["license"]["status"]) {
            "known" => 2,
            "requires_review" => 1,
            _ => 0,
        };
        let shape = match &*format {
            "svg" => 2,
            "png" => 1,
            _ => 0,
        };
        let vouched = match &*word(&one["verification"]) {
            "artist_verified" => 3,
            "verified" => 2,
            "unverified" => 1,
            _ => 0,
        };
        let score = license * 1000 + shape * 100 + vouched * 10 + u32::from(aspect >= 1.4);
        let better = best.as_ref().is_none_or(|((held, held_area), _)| {
            score > *held || (score == *held && area > *held_area)
        });
        if better {
            let found = Signature {
                image: image.to_owned(),
                aspect,
                svg: format == "svg",
            };
            best = Some(((score, area), found));
        }
    }
    best.map(|(_, signature)| signature)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn picks_the_signature_the_phone_would() {
        let answer = json!({ "signatures": [
            { "url": "https://a.example/plain.png", "width": 900, "height": 300 },
            { "asset": { "url": "https://a.example/ink", "format": "SVG", "width": 100, "height": 50 },
              "license": { "status": "known" } },
            { "asset": "https://a.example/bigger.svg", "width": 400, "height": 200,
              "license": { "status": "known" } },
            { "url": "file:///not-asked" },
        ] });
        let found = best(&answer).unwrap();
        assert_eq!(found.image, "https://a.example/bigger.svg");
        assert_eq!((found.aspect, found.svg), (2.0, true));
        assert_eq!(best(&json!({ "matches": [] })), None);
    }

    #[test]
    fn keeps_an_address_or_the_services_own() {
        assert_eq!(tidy(" https://a.example// "), "https://a.example");
        assert_eq!(tidy("  "), DEFAULT);
        let saved = json!({ "enabled": false });
        let settings = Settings::from(Some(&saved));
        assert!(!settings.enabled && settings.api_url == DEFAULT);
    }
}
