//! Picks up where the listener left off, from the same `playback.json` as 2.x.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::timeline::{Source, SourceKind};
use crate::{model::Track, store::JsonFile};

/// How many earlier songs are remembered.
const RECENT: usize = 12;
/// What 2.x calls the account when nobody is signed in.
pub const ANONYMOUS: &str = "anonymous";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Resume {
    pub account_id: Option<String>,
    pub track: Track,
    pub position_sec: f64,
    pub duration_sec: f64,
    pub source: Option<Source>,
    /// Other ids this same song was played under.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub alias_video_ids: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub recent_video_ids: Vec<String>,
    /// The newest song in YouTube's history when this was saved.
    pub last_yt_video_id: Option<String>,
    pub saved_at: u64,
}

impl Resume {
    pub fn read(file: &JsonFile) -> Option<Self> {
        let keys = [
            "accountId",
            "track",
            "positionSec",
            "durationSec",
            "source",
            "aliasVideoIds",
            "recentVideoIds",
            "lastYtVideoId",
            "savedAt",
        ];
        let known = keys.map(|key| Some((key.to_owned(), file.get(key)?.clone())));
        let saved: Self =
            serde_json::from_value(Value::Object(known.into_iter().flatten().collect())).ok()?;
        (!saved.track.video_id.is_empty()).then_some(saved)
    }

    /// Takes the place of what was saved before. The song played until now joins the recent ones.
    pub fn write(mut self, file: &mut JsonFile) {
        if let Some(before) = Self::read(file) {
            let mut recent = before.recent_video_ids;
            if before.track.video_id != self.track.video_id {
                recent.insert(0, before.track.video_id);
            } else {
                self.alias_video_ids = before.alias_video_ids;
            }
            recent.retain(|id| *id != self.track.video_id);
            recent.truncate(RECENT);
            self.recent_video_ids = recent;
            self.last_yt_video_id = self.last_yt_video_id.or(before.last_yt_video_id);
        }
        self.saved_at = crate::youtube::now() * 1000;
        for key in ["aliasVideoIds", "recentVideoIds"] {
            file.remove(key);
        }
        if let Value::Object(entries) = json!(self) {
            for (key, value) in entries {
                file.set(&key, value);
            }
        }
    }
}

/// Signed in, another device may have played something newer. YouTube's latest song wins,
/// unless it is this device's own or one this device already knew of.
pub fn choose(latest: Option<Track>, saved: Option<Resume>, account_id: &str) -> Option<Resume> {
    let saved = saved.filter(|saved| {
        let account = saved.account_id.as_deref();
        account.is_none_or(|account| account == account_id)
    });
    let Some(latest) = latest else { return saved };
    let id = &latest.video_id;
    if let Some(mut saved) = saved
        && (saved.track.video_id == *id
            || saved.last_yt_video_id.as_ref() == Some(id)
            || saved.alias_video_ids.contains(id)
            || saved.recent_video_ids.contains(id))
    {
        saved.last_yt_video_id = Some(latest.video_id);
        return Some(saved);
    }
    Some(Resume {
        account_id: Some(account_id.to_owned()),
        duration_sec: latest.duration_sec.unwrap_or(0.0),
        last_yt_video_id: Some(id.clone()),
        source: Some(Source {
            title: "Recently Played".into(),
            kind: SourceKind::Other,
            id: None,
        }),
        track: latest,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str) -> Track {
        Track {
            video_id: id.into(),
            ..Default::default()
        }
    }

    fn saved(id: &str) -> Resume {
        Resume {
            account_id: Some("0:own".into()),
            track: track(id),
            position_sec: 42.0,
            recent_video_ids: vec!["older".into()],
            last_yt_video_id: Some("seen".into()),
            ..Default::default()
        }
    }

    #[test]
    fn another_devices_song_wins_only_when_it_is_newer() {
        let pick = |latest: Option<&str>, account| {
            let chosen = choose(latest.map(track), Some(saved("here")), account)?;
            Some((chosen.track.video_id, chosen.position_sec))
        };
        let here = Some(("here".to_owned(), 42.0));
        assert_eq!(pick(None, "0:own"), here);
        assert_eq!(pick(Some("here"), "0:own"), here);
        assert_eq!(pick(Some("seen"), "0:own"), here);
        assert_eq!(pick(Some("older"), "0:own"), here);
        assert_eq!(pick(Some("new"), "0:own"), Some(("new".into(), 0.0)));
        assert_eq!(pick(None, "1:own"), None);
    }
}
