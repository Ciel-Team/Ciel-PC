//! Asks YouTube for a song's sound, the way Ciel's first choice of client does.

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";
/// Best first: Opus at about 128 kbps, then AAC at 128 kbps for the few songs without Opus.
const WANTED: [u64; 2] = [251, 140];

pub struct Song {
    pub url: String,
    pub bytes: u64,
    pub seconds: f64,
}

/// The one client every request goes through, so they all carry the same identity.
pub fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        .build()
        .into()
}

/// The anonymous visitor id YouTube hands every new browser.
pub fn visitor_id(agent: &ureq::Agent) -> Result<String> {
    let text = agent
        .get("https://www.youtube.com/sw.js_data")
        .call()?
        .body_mut()
        .read_to_string()?;
    let data: Value = serde_json::from_str(text.trim_start_matches(")]}'"))?;
    data.pointer("/0/2/0/0/13")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .context("YouTube sent no visitor id")
}

pub fn resolve(agent: &ureq::Agent, visitor: &str, id: &str) -> Result<Song> {
    let request = json!({
        "videoId": id,
        "contentCheckOk": true,
        "racyCheckOk": true,
        "context": { "client": {
            "hl": "en",
            "gl": "US",
            "visitorData": visitor,
            "clientName": "VISIONOS",
            "clientVersion": "1.02",
            "deviceMake": "Apple",
            "deviceModel": "RealityDevice17,1",
            "osName": "visionOS",
            "osVersion": "26.5.23O471",
            "platform": "MOBILE",
            "userAgent": USER_AGENT,
        }},
    });
    let answer: Value = agent
        .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
        .send_json(&request)?
        .body_mut()
        .read_json()?;

    let status = &answer["playabilityStatus"];
    if status["status"] != "OK" {
        bail!("refused: {} ({})", status["status"], status["reason"]);
    }
    let formats = answer["streamingData"]["adaptiveFormats"]
        .as_array()
        .context("no streams")?;
    let format = WANTED
        .iter()
        .find_map(|itag| formats.iter().find(|f| f["itag"] == *itag))
        .context("no sound we can play")?;
    let number = |key: &str| format[key].as_str().and_then(|n| n.parse::<u64>().ok());
    Ok(Song {
        url: format["url"]
            .as_str()
            .context("the link is scrambled")?
            .to_owned(),
        bytes: number("contentLength").context("no size given")?,
        seconds: number("approxDurationMs").context("no length given")? as f64 / 1000.0,
    })
}
