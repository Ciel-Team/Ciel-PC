//! Finds where a song's sound is, always as a signed-out visitor: YouTube refuses
//! the player that gives open links any request that carries an account.

use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use thiserror::Error;

use super::{
    YouTube,
    client::{USER_AGENT, persist},
    read::list,
};

/// Best first: Opus at about 128 kbps, then AAC for the few songs without Opus.
const WANTED: [u64; 2] = [251, 140];
/// With YouTube Premium Audio: the ~256 kbps Opus a Premium account is given first.
const PREMIUM: [u64; 3] = [774, 251, 140];
/// The picture of a music video, H.264 so Windows decodes it itself: 720p, then 480p or 360p.
const PICTURE: [u64; 3] = [136, 135, 134];
/// YouTube slows down a single request much bigger than this.
const PART: u64 = 4 << 20;
/// A refusal that is about the song itself isn't asked about again for this long.
const REMEMBERED: Duration = Duration::from_secs(10 * 60);
/// About two in five new visitors are refused too, so this many in a row rarely are.
const RENEWALS: usize = 5;

/// The sound of one song, on YouTube's servers.
#[derive(Clone, Debug)]
pub struct Stream {
    pub url: String,
    pub bytes: u64,
    pub seconds: f64,
    /// For Stats for Nerds: "opus · 48 kHz · 160 kbps · Stereo · itag 251 · YouTube (visionOS)".
    pub about: String,
}

/// Why a song won't play, in words for the person listening.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
#[error("{reason}")]
pub struct Refusal {
    pub reason: String,
    /// About the song itself, so asking again soon won't help.
    settled: bool,
}

#[derive(Default)]
pub struct Refusals(Mutex<HashMap<String, (Refusal, Instant)>>);

impl Refusals {
    fn known(&self, id: &str) -> Option<Refusal> {
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        known.retain(|_, (_, at)| at.elapsed() < REMEMBERED);
        known.get(id).map(|(refusal, _)| refusal.clone())
    }

    fn remember(&self, id: &str, refusal: &Refusal) {
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        known.insert(id.to_owned(), (refusal.clone(), Instant::now()));
    }
}

impl YouTube {
    pub fn stream(&self, id: &str) -> Result<Stream, Refusal> {
        if let Some(refusal) = self.refusals.known(id) {
            return Err(refusal);
        }
        let wanted: &[u64] = match crate::choices::on(&crate::choices::PREMIUM_AUDIO) {
            true => &PREMIUM,
            false => &WANTED,
        };
        self.find(id, wanted).inspect_err(|refusal| {
            if refusal.settled {
                self.refusals.remember(id, refusal);
            }
        })
    }

    /// Where a video's picture is, without its sound.
    pub fn video(&self, id: &str) -> Result<Stream, Refusal> {
        self.find(id, &PICTURE).map_err(|_| Refusal {
            reason: "This song has no video.".into(),
            settled: true,
        })
    }

    /// Saves a video's picture to a file, part by part, as Ciel fetches sound.
    pub fn save_video(&self, id: &str, file: &std::path::Path) -> anyhow::Result<()> {
        let stream = self.video(id)?;
        Ok(std::fs::write(file, self.read_all(&stream, |_| true)?)?)
    }

    /// Where the song is as AAC in an M4A file, the kind 2.x saves.
    pub fn m4a(&self, id: &str) -> Result<Stream, Refusal> {
        self.find(id, &WANTED[1..])
    }

    /// The whole song as M4A, for a download.
    pub fn read_m4a(&self, id: &str) -> anyhow::Result<Vec<u8>> {
        self.read_all(&self.m4a(id)?, |_| true)
    }

    /// The whole file, part by part. `going` hears how far it got, from 0 to 1, and
    /// stops it by answering false.
    pub fn read_all(
        &self,
        stream: &Stream,
        mut going: impl FnMut(f64) -> bool,
    ) -> anyhow::Result<Vec<u8>> {
        let mut all = Vec::with_capacity(stream.bytes as usize);
        while (all.len() as u64) < stream.bytes {
            let from = all.len() as u64;
            if !going(from as f64 / stream.bytes as f64) {
                anyhow::bail!("stopped");
            }
            let to = (from + PART).min(stream.bytes);
            let range = format!("bytes={from}-{}", to - 1);
            let part = persist(|| {
                let request = self.agent.get(&stream.url).header("Range", &range);
                request
                    .call()?
                    .body_mut()
                    .with_config()
                    .limit(PART)
                    .read_to_vec()
            })?;
            anyhow::ensure!(!part.is_empty(), "the file stopped arriving");
            all.extend(part);
        }
        going(1.0);
        Ok(all)
    }

    /// YouTube refuses some visitors all but the start of every song, and asking again
    /// never helps, so an address whose end is refused is asked for as a new visitor.
    fn find(&self, id: &str, wanted: &[u64]) -> Result<Stream, Refusal> {
        let unreachable = |error: &dyn std::fmt::Display| Refusal {
            reason: format!("YouTube can’t be reached: {error}"),
            settled: false,
        };
        for _ in 0..RENEWALS {
            let answer = self.ask_player(id).map_err(|error| unreachable(&error))?;
            let stream = read_stream(&answer, wanted)?;
            let end = format!("bytes={}-", stream.bytes.saturating_sub(1));
            let tried = self.agent.get(&stream.url).header("Range", &end).call();
            if !matches!(tried, Err(ureq::Error::StatusCode(403))) {
                return Ok(stream);
            }
            self.renew_visitor().map_err(|error| unreachable(&error))?;
        }
        let answer = self.ask_player(id).map_err(|error| unreachable(&error))?;
        read_stream(&answer, wanted)
    }

    fn ask_player(&self, id: &str) -> Result<Value, ureq::Error> {
        let request = json!({
            "videoId": id,
            "contentCheckOk": true,
            "racyCheckOk": true,
            "context": { "client": {
                "hl": "en",
                "gl": self.country,
                "visitorData": self.visitor(),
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
        persist(|| {
            let url = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
            let mut answer = self.agent.post(url).send_json(&request)?;
            answer.body_mut().read_json()
        })
    }
}

/// A song being fetched piece by piece.
pub struct Download {
    youtube: YouTube,
    id: String,
    pub stream: Stream,
}

impl Download {
    pub fn start(youtube: &YouTube, id: &str) -> Result<Self, Refusal> {
        Ok(Self {
            stream: youtube.stream(id)?,
            youtube: youtube.clone(),
            id: id.to_owned(),
        })
    }

    /// The bytes from one place up to, but not including, another.
    pub fn read(&mut self, from: u64, to: u64) -> Result<Vec<u8>, Refusal> {
        let problem = match self.fetch(from, to) {
            // Links stop working after some hours, so ask for a new one, once.
            Err(ureq::Error::StatusCode(403 | 410)) => {
                let new = self.youtube.stream(&self.id)?;
                if new.bytes == self.stream.bytes {
                    self.stream = new;
                }
                self.fetch(from, to)
            }
            done => done,
        };
        problem.map_err(|error| Refusal {
            reason: match error {
                ureq::Error::StatusCode(403) if from > 0 => {
                    "Right now, YouTube only lets Ciel play the start of songs.".into()
                }
                error => format!("The song stopped arriving: {error}"),
            },
            settled: false,
        })
    }

    fn fetch(&self, from: u64, to: u64) -> Result<Vec<u8>, ureq::Error> {
        let range = format!("bytes={from}-{}", to.saturating_sub(1));
        persist(|| {
            let request = self.youtube.agent.get(&self.stream.url);
            let mut answer = request.header("Range", &range).call()?;
            answer.body_mut().read_to_vec()
        })
    }
}

fn read_stream(answer: &Value, wanted: &[u64]) -> Result<Stream, Refusal> {
    let verdict = &answer["playabilityStatus"];
    if verdict["status"] != "OK" {
        let said = verdict["reason"].as_str().unwrap_or_default();
        return Err(refusal(said, verdict["status"] == "ERROR"));
    }
    let formats = list(&answer["streamingData"]["adaptiveFormats"]);
    let stream = wanted
        .iter()
        .filter_map(|itag| formats.iter().find(|format| format["itag"] == *itag))
        .find_map(|format| {
            let number = |key: &str| format[key].as_str()?.parse::<u64>().ok();
            Some(Stream {
                url: format["url"].as_str()?.to_owned(),
                bytes: number("contentLength")?,
                seconds: number("approxDurationMs")? as f64 / 1000.0,
                about: about(format),
            })
        });
    stream.ok_or_else(|| Refusal {
        reason: "YouTube gave no sound Ciel can play for this song.".into(),
        settled: false,
    })
}

/// Puts YouTube's reason in Ciel's words, and tells whether it is about the song itself.
fn refusal(said: &str, is_error: bool) -> Refusal {
    let lower = said.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|word| lower.contains(word));
    let about_the_song = if says(&[
        "confirm your age",
        "age-restricted",
        "inappropriate for some users",
    ]) {
        "This song is age-restricted. It only plays in YouTube Music."
    } else if says(&["country", "region"]) {
        "This song isn’t available in your country."
    } else if says(&["private"]) {
        "This song is private."
    } else if says(&["terminated"]) {
        "The channel behind this song was closed."
    } else if says(&["premium"]) {
        "This song needs YouTube Music Premium."
    } else if is_error && says(&["removed", "no longer available", "does not exist"]) {
        "This song was removed from YouTube."
    } else {
        let reason = match said {
            "" => "YouTube wouldn’t play this song.".into(),
            said => format!("YouTube wouldn’t play this song: {said}"),
        };
        return Refusal {
            reason,
            settled: false,
        };
    };
    Refusal {
        reason: about_the_song.into(),
        settled: true,
    }
}

/// A format in Ciel Desktop's words for it (`describeStream`).
fn about(format: &Value) -> String {
    let mime = format["mimeType"].as_str().unwrap_or_default();
    let codec = mime
        .split("codecs=\"")
        .nth(1)
        .and_then(|c| c.split(['"', '.']).next());
    let codec = match codec {
        Some("mp4a") => Some("AAC".to_owned()),
        other => other.map(str::to_owned),
    };
    let rate = format["audioSampleRate"]
        .as_str()
        .and_then(|r| r.parse::<f64>().ok());
    let bits = format["averageBitrate"]
        .as_u64()
        .or(format["bitrate"].as_u64());
    let channels = format["audioChannels"].as_u64().map(|c| match c {
        1 => "Mono".to_owned(),
        2 => "Stereo".to_owned(),
        c => format!("{c} channels"),
    });
    [
        codec,
        rate.map(|r| format!("{} kHz", (r / 100.0).round() / 10.0)),
        bits.map(|b| format!("{} kbps", (b as f64 / 1000.0).round())),
        channels,
        format["itag"].as_u64().map(|i| format!("itag {i}")),
        // The client asked, as 2.x names it: YouTube (its client).
        Some("YouTube (visionOS)".to_owned()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(status: &str, reason: &str) -> Refusal {
        let answer = json!({ "playabilityStatus": { "status": status, "reason": reason } });
        read_stream(&answer, &WANTED).unwrap_err()
    }

    #[test]
    fn says_plainly_why_a_song_wont_play() {
        let age = refused("LOGIN_REQUIRED", "Sign in to confirm your age");
        assert!(age.settled && age.reason.contains("age-restricted"));
        let country = refused("UNPLAYABLE", "Not available in your country");
        assert!(country.settled && country.reason.contains("country"));
        // This is about the visitor, not the song, so it may be asked again.
        assert!(!refused("LOGIN_REQUIRED", "Sign in to confirm you’re not a bot").settled);
        assert!(!refused("UNPLAYABLE", "").settled);
    }

    #[test]
    fn takes_opus_first_and_never_a_scrambled_link() {
        let format = |itag: u64, url: &str| {
            json!({ "itag": itag, url: "https://x", "contentLength": "9",
                "approxDurationMs": "1500" })
        };
        let answer = |formats: Value| {
            json!({ "playabilityStatus": { "status": "OK" },
                "streamingData": { "adaptiveFormats": formats } })
        };
        let both = answer(json!([format(140, "url"), format(251, "url")]));
        let found = read_stream(&both, &WANTED).unwrap();
        assert_eq!((found.bytes, found.seconds), (9, 1.5));
        let scrambled = answer(json!([format(251, "signatureCipher")]));
        assert!(read_stream(&scrambled, &WANTED).is_err());
    }

    #[test]
    fn remembers_a_settled_refusal() {
        let refusals = Refusals::default();
        assert_eq!(refusals.known("a"), None);
        refusals.remember("a", &refusal("This video is private", true));
        assert_eq!(refusals.known("a").unwrap().reason, "This song is private.");
    }
}
