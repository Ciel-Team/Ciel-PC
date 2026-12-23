//! The messages, with the same field names as the phone and web apps use.

use serde::{Deserialize, Serialize};

use crate::addons::verify::Jwk;

use crate::model::{Named, Track};

pub const VERSION: u32 = 1;
pub const DEFAULT_PORT: u16 = 47231;
pub const PATH: &str = "/connect";
pub const QUEUE_AHEAD: usize = 150;
pub const QUEUE_BEHIND: usize = 20;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Hello {
    pub v: u32,
    pub id: String,
    pub name: String,
    pub platform: String,
    pub form: String,
    pub app: String,
    /// Base64, 16 bytes.
    pub nonce: String,
    /// From the phone only: it holds a pairing key for us.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub known: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ConnectTrack {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<String>,
    pub explicit: bool,
}

/// A YouTube video id: the only kind of song this computer can play from the phone.
pub fn is_portable(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

impl From<&Track> for ConnectTrack {
    fn from(track: &Track) -> Self {
        let first = track.artists.first();
        Self {
            id: track.video_id.clone(),
            title: track.title.clone(),
            artist: Some(track.artist_line()),
            artist_id: first.and_then(|artist| artist.id.clone()),
            album: track.album.as_ref().map(|album| album.name.clone()),
            album_id: track.album.as_ref().and_then(|album| album.id.clone()),
            duration_ms: track.duration_sec.map(|seconds| (seconds * 1000.0) as u64),
            thumbnail: track.thumbnail.clone(),
            explicit: track.explicit,
        }
    }
}

impl From<&ConnectTrack> for Track {
    fn from(track: &ConnectTrack) -> Self {
        let artists = track
            .artist
            .iter()
            .map(|name| Named {
                name: name.clone(),
                id: track.artist_id.clone(),
            })
            .collect();
        Self {
            video_id: track.id.clone(),
            title: track.title.clone(),
            artists,
            album: track.album.as_ref().map(|name| Named {
                name: name.clone(),
                id: track.album_id.clone(),
            }),
            duration_sec: track.duration_ms.map(|ms| (ms / 1000) as f64),
            explicit: track.explicit,
            thumbnail: track.thumbnail.clone(),
            ..Track::default()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct State {
    /// Something is loaded and this device is the one playing it.
    pub active: bool,
    pub playing: bool,
    pub buffering: bool,
    pub ended: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track: Option<ConnectTrack>,
    /// As of the moment the frame was sent.
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: f64,
    /// "off", "all" or "one".
    pub repeat: String,
    pub shuffle: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate: Option<f64>,
    /// Karaoke on or off, and how loud its vocals are (0 to 1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub karaoke: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub karaoke_level: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Load {
    pub tracks: Vec<ConnectTrack>,
    pub index: i64,
    pub position_ms: u64,
    pub playing: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shuffle: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Control {
    /// play, pause, seek, next, previous, jump, volume, repeat, shuffle, autoplay, karaoke
    /// or stop.
    pub action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shuffle: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autoplay: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub karaoke: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub karaoke_level: Option<f64>,
}

impl Control {
    pub fn new(action: &str) -> Self {
        Self {
            action: action.into(),
            ..Self::default()
        }
    }
}

/// What goes either way once the session is sealed.
/// Anything else a phone sends is read as Other and left unanswered.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Message {
    Ready {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    Error {
        #[serde(default)]
        code: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    Ping {
        at: f64,
    },
    Pong {
        at: f64,
    },
    State(State),
    Queue {
        #[serde(default)]
        tracks: Vec<ConnectTrack>,
        #[serde(default)]
        index: i64,
    },
    Load(Load),
    Control(Control),
    Release {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stop: Option<bool>,
    },
    Device {
        name: String,
    },
    /// A song liked or unliked on one device, so the other's star follows at once.
    Favorite {
        id: String,
        liked: bool,
    },
    /// The computer asking the phone for a song's lyrics; answered with [`Message::Lyrics`].
    LyricsRequest {
        id: String,
        title: String,
        artist: String,
        duration_ms: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        album: Option<String>,
    },
    Lyrics {
        id: String,
        found: bool,
        #[serde(default)]
        source: Option<String>,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        lines: Vec<super::lyrics::WireLine>,
    },
    /// The phone fetching an addon's address for the computer.
    AddonRelayRequest {
        id: String,
        url: String,
    },
    AddonRelayResponse {
        id: String,
        status: u16,
        body: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        content_type: Option<String>,
    },
    /// The computer asking the phone to approve its key for protected addons.
    AddonEnrollRequest {
        id: String,
        challenge: String,
        public_key: Jwk,
        signature: String,
        child_id: String,
    },
    AddonEnrollResponse {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        token: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expires_at: Option<f64>,
    },
    /// Asks for the other side's addons; answered with [`Message::Addons`].
    AddonsRequest,
    Addons {
        addons: Vec<ConnectAddon>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        relay_version: Option<u32>,
    },
    /// Who each side is to Ciel Link, so that pairing once serves both. The computer says
    /// it to a phone it has no Link pairing with, and the phone answers.
    Link {
        id: String,
        name: String,
        port: u16,
    },
    #[serde(other)]
    Other,
}

/// An addon as Connect sends it; its address can carry a token, so it only travels sealed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ConnectAddon {
    pub url: String,
    pub name: String,
    /// addon, or module: one only the phone can run.
    pub kind: String,
    pub relay_enabled: bool,
}

/// The stretch of a queue sent to the phone: up to 20 before the song and 150 after,
/// only songs it can play; their places in the whole queue, and the song's in the window.
pub fn queue_window(ids: &[&str], index: usize) -> (Vec<usize>, i64) {
    if index >= ids.len() {
        return (Vec::new(), -1);
    }
    let start = index.saturating_sub(QUEUE_BEHIND);
    let end = (index + QUEUE_AHEAD + 1).min(ids.len());
    let positions: Vec<usize> = (start..end).filter(|&i| is_portable(ids[i])).collect();
    let at = positions
        .iter()
        .position(|&i| i == index)
        .map_or(-1, |at| at as i64);
    (positions, at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_read_and_write_as_the_phone_has_them() {
        let state: Message = serde_json::from_str(r#"{"t":"state","active":true,"playing":true,"positionMs":1200,"durationMs":200000,"volume":1,"repeat":"off","shuffle":false,"track":{"id":"dQw4w9WgXcQ","title":"A"}}"#).unwrap();
        let Message::State(state) = state else {
            panic!("not a state")
        };
        assert_eq!(
            (state.position_ms, state.track.unwrap().id.as_str()),
            (1200, "dQw4w9WgXcQ")
        );
        let sent = serde_json::to_value(Message::Control(Control {
            position_ms: Some(5),
            ..Control::new("seek")
        }))
        .unwrap();
        assert_eq!(
            sent,
            serde_json::json!({ "t": "control", "action": "seek", "positionMs": 5 })
        );
        let liked: Message =
            serde_json::from_str(r#"{"t":"favorite","id":"dQw4w9WgXcQ","liked":true}"#).unwrap();
        assert!(matches!(liked, Message::Favorite { liked: true, .. }));
        let asked = serde_json::to_value(Message::AddonsRequest).unwrap();
        assert_eq!(asked, serde_json::json!({ "t": "addonsRequest" }));
        let unknown: Message = serde_json::from_str(r#"{"t":"somethingNew","id":"x"}"#).unwrap();
        assert_eq!(unknown, Message::Other);
    }

    #[test]
    fn the_window_keeps_what_the_phone_can_play_around_the_song() {
        let ids = ["aaaaaaaaaaa", "file.mp3", "bbbbbbbbbbb", "ccccccccccc"];
        assert_eq!(queue_window(&ids, 2), (vec![0, 2, 3], 1));
        assert_eq!(queue_window(&ids, 1).1, -1);
    }
}
