//! Listen Together: shared listening on Ciel's server, the same as version 2 and the
//! phone. This holds what a party is, its links and the server clock; `client.rs` talks
//! to the server.

mod client;

use std::{
    sync::OnceLock,
    time::{Duration, Instant},
};

pub use client::{Activity, Client, Connection, Identity, PartyError, State};
use serde::{Deserialize, Serialize};

pub use crate::presence::SERVER;

pub const CODE_LENGTH: usize = 6;
const INVITE_ORIGIN: &str = "https://ciel.party";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PartyTrack {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub thumbnail_url: Option<String>,
    pub duration_ms: Option<u64>,
    pub from_autoplay: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Member {
    pub member_id: String,
    pub user_id: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub is_host: bool,
    pub connected: bool,
    pub joined_at_ms: i64,
    pub last_seen_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Playback {
    pub seq: i64,
    pub track: Option<PartyTrack>,
    pub queue_seq: i64,
    pub queue_length: i64,
    pub queue_index: i64,
    pub is_playing: bool,
    pub position_ms: i64,
    /// The server's moment from which a playing song counts on from `position_ms`.
    pub anchor_ms: i64,
    pub effective_position_ms: i64,
    pub updated_by: Option<String>,
    pub started_by: Option<String>,
    pub started_by_name: Option<String>,
    pub autoplay_enabled: bool,
    pub updated_at_ms: i64,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            seq: 0,
            track: None,
            queue_seq: 0,
            queue_length: 0,
            queue_index: -1,
            is_playing: false,
            position_ms: 0,
            anchor_ms: 0,
            effective_position_ms: 0,
            updated_by: None,
            started_by: None,
            started_by_name: None,
            autoplay_enabled: false,
            updated_at_ms: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PartyQueue {
    pub seq: i64,
    pub index: i64,
    pub items: Vec<PartyTrack>,
}

impl Default for PartyQueue {
    fn default() -> Self {
        Self {
            seq: 0,
            index: -1,
            items: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Snapshot {
    pub code: String,
    pub created_at_ms: i64,
    pub max_members: i64,
    pub host_only_control: bool,
    pub members: Vec<Member>,
    pub playback: Playback,
    pub queue: PartyQueue,
    pub server_ms: i64,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            code: String::new(),
            created_at_ms: 0,
            max_members: 5,
            host_only_control: false,
            members: Vec::new(),
            playback: Playback::default(),
            queue: PartyQueue::default(),
            server_ms: 0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Preview {
    pub code: String,
    pub host_name: String,
    pub member_count: i64,
    pub max_members: i64,
    pub is_full: bool,
    pub members: Vec<Member>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Membership {
    code: String,
    token: String,
    you: Member,
    party: Snapshot,
}

/// Six letters or digits, from whatever was typed or pasted.
pub fn clean_code(raw: &str) -> Option<String> {
    let code: String = raw
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_uppercase();
    (code.len() == CODE_LENGTH).then_some(code)
}

/// A server's address with its scheme and without a trailing slash.
pub fn clean_server(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_lowercase();
    let full = if lower.starts_with("http://") || lower.starts_with("https://") {
        trimmed.to_owned()
    } else {
        format!("https://{trimmed}")
    };
    url::Url::parse(&full)
        .ok()
        .filter(|url| url.host_str().is_some())
        .map(|_| full)
}

/// The code and server of `https://ciel.party/invite/ABC123` or `ciel://party/ABC123`.
pub fn read_invite(link: &str) -> Option<(String, Option<String>)> {
    let url = url::Url::parse(link.trim()).ok()?;
    let server = url
        .query_pairs()
        .find(|(key, _)| key == "server")
        .and_then(|(_, value)| clean_server(&value));
    match url.scheme() {
        "ciel" if url.host_str()?.eq_ignore_ascii_case("party") => {
            let path = url.path().trim_matches('/');
            let code = if path.is_empty() {
                url.query_pairs()
                    .find(|(key, _)| key == "code")?
                    .1
                    .into_owned()
            } else {
                path.to_owned()
            };
            clean_code(&code).map(|code| (code, server))
        }
        "http" | "https" => {
            let code = url.path().strip_prefix("/invite/")?;
            (code.len() == CODE_LENGTH && code.chars().all(|c| c.is_ascii_alphanumeric()))
                .then(|| (code.to_uppercase(), server))
        }
        _ => None,
    }
}

pub fn invite(code: &str, server: Option<&str>) -> String {
    let origin = server
        .map(|s| s.trim_end_matches('/'))
        .filter(|s| !s.eq_ignore_ascii_case(INVITE_ORIGIN) && *s != SERVER);
    format!(
        "{}/invite/{}",
        origin.unwrap_or(INVITE_ORIGIN),
        code.to_uppercase()
    )
}

/// Milliseconds on a clock that never jumps, for timing against the server.
pub fn local_ms() -> i64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as i64
}

/// The server's time, from the pings with the shortest round trips (version 2's `ServerClock`).
#[derive(Default)]
pub struct Clock {
    /// Offset, round trip and when it was taken.
    samples: Vec<(i64, i64, i64)>,
    pub offset: Option<i64>,
    pub round_trip: i64,
}

impl Clock {
    const WINDOW: usize = 12;
    const FRESH: Duration = Duration::from_secs(120);

    pub fn record(&mut self, sent: i64, server: i64, received: i64) {
        let round_trip = (received - sent).max(0);
        self.samples
            .push((server - (sent + round_trip / 2), round_trip, received));
        if self.samples.len() > Self::WINDOW {
            self.samples.remove(0);
        }
        let cutoff = received - Self::FRESH.as_millis() as i64;
        let fresh: Vec<_> = self
            .samples
            .iter()
            .filter(|sample| sample.2 >= cutoff)
            .collect();
        let usable = if fresh.is_empty() {
            self.samples.iter().collect()
        } else {
            fresh
        };
        if let Some(best) = usable.into_iter().min_by_key(|sample| sample.1) {
            (self.offset, self.round_trip) = (Some(best.0), best.1);
        }
    }

    pub fn server_now(&self) -> Option<i64> {
        self.offset.map(|offset| local_ms() + offset)
    }
}

impl Playback {
    /// Where the party's song is at the server's `now`.
    pub fn position_at(&self, now: Option<i64>) -> Option<i64> {
        let track = self.track.as_ref()?;
        if !self.is_playing {
            return Some(self.position_ms);
        }
        let Some(now) = now else {
            return Some(self.effective_position_ms);
        };
        let position = self.position_ms + (now - self.anchor_ms).max(0);
        Some(
            track
                .duration_ms
                .map_or(position, |duration| position.min(duration as i64)),
        )
    }
}

/// Where `id` is in the party's queue: at the index the playback names if it is there,
/// otherwise the nearest after it (version 2's `partyQueueIndexOf`).
pub fn queue_index(queue: &PartyQueue, playback: &Playback, id: &str) -> Option<usize> {
    let hint = if playback.queue_seq == queue.seq {
        playback.queue_index
    } else {
        queue.index
    };
    if hint >= 0
        && queue
            .items
            .get(hint as usize)
            .is_some_and(|item| item.video_id == id)
    {
        return Some(hint as usize);
    }
    let distance = |i: i64| {
        if i >= hint {
            i - hint
        } else {
            (hint - i) * 2 + 1
        }
    };
    (0..queue.items.len())
        .filter(|&i| queue.items[i].video_id == id)
        .min_by_key(|&i| distance(i as i64))
}

/// Who joins, for a channel saved as `<login>:<page or own>`: as version 2 hashes it, so the
/// same person is the same member in both apps.
pub fn user_id(channel: &str) -> String {
    use sha2::{Digest, Sha256};
    let login = channel.split(':').next().unwrap_or_default();
    let hash = Sha256::digest(format!("{login}:{channel}"));
    hash.iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests;
