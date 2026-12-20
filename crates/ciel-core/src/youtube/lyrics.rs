//! The lyrics YouTube itself has for a video: its Lyrics tab, and its captions.

use anyhow::{Context, Result};
use base64::{Engine, prelude::BASE64_STANDARD};
use serde_json::{Value, json};

use super::{
    YouTube,
    client::{MUSIC, persist},
    read::{find, find_all, list, raw_text, string},
};
use crate::lyrics::Line;

/// Only the phone's app is given lyrics with times.
const PHONE: &str = "ANDROID_MUSIC";
const PHONE_VERSION: &str = "7.21.50";

impl YouTube {
    /// The Lyrics tab of a video: line by line if it can, else the bare words.
    pub fn lyrics(&self, id: &str) -> Result<Vec<Line>> {
        let reply = self.call("next", json!({ "videoId": id }))?;
        let tab = tab(&reply).context("this song has no Lyrics tab")?;
        if let Ok(reply) = self.browse_as_phone(&tab) {
            let lines = timed(&reply);
            if !lines.is_empty() {
                return Ok(lines);
            }
        }
        let reply = self.call("browse", json!({ "browseId": tab }))?;
        Ok(untimed(&reply))
    }

    /// What is said in a video, as its captions time it.
    pub fn captions(&self, id: &str) -> Result<Vec<Line>> {
        // A tiny protobuf: field 1, its length, the id.
        let mut params = vec![10, u8::try_from(id.len())?];
        params.extend(id.bytes());
        let params = BASE64_STANDARD.encode(params);
        let reply = self.call("get_transcript", json!({ "params": params }))?;
        let cues = find_all(&reply, "transcriptCueRenderer");
        let mut lines: Vec<Line> = cues.into_iter().filter_map(cue).collect();
        lines.sort_by_key(|line| line.from);
        Ok(lines)
    }

    fn browse_as_phone(&self, tab: &str) -> Result<Value> {
        let body = json!({
            "browseId": tab,
            "context": { "client": {
                "clientName": PHONE,
                "clientVersion": PHONE_VERSION,
                "androidSdkVersion": 33,
                "osName": "Android",
                "osVersion": "13",
                "platform": "MOBILE",
                "hl": "en",
                "gl": self.country,
                "visitorData": self.visitor(),
            }},
        });
        let url = format!("{MUSIC}/youtubei/v1/browse?prettyPrint=false");
        let reply = persist(|| {
            let mut answer = self.agent.post(&url).send_json(&body)?;
            answer.body_mut().read_json()
        });
        Ok(reply?)
    }
}

/// Found by what it is, since its name is translated.
fn tab(reply: &Value) -> Option<String> {
    let ends = find_all(reply, "browseEndpoint").into_iter();
    let mut tabs = ends.filter(|end| {
        find(end, "browseEndpointContextMusicConfig")["pageType"] == "MUSIC_PAGE_TYPE_TRACK_LYRICS"
    });
    string(&tabs.next()?["browseId"])
}

/// YouTube writes these numbers as text, or not.
fn milliseconds(value: &Value) -> Option<i64> {
    value.as_i64().or_else(|| value.as_str()?.parse().ok())
}

fn timed(reply: &Value) -> Vec<Line> {
    let rows = list(find(reply, "timedLyricsData")).iter();
    let mut lines: Vec<Line> = rows
        .filter_map(|row| {
            let text = row["lyricLine"].as_str()?.trim();
            let from = milliseconds(&row["cueRange"]["startTimeMilliseconds"])?;
            let until = milliseconds(&row["cueRange"]["endTimeMilliseconds"]);
            (!text.is_empty()).then(|| Line {
                until,
                ..Line::plain(from, text)
            })
        })
        .collect();
    lines.sort_by_key(|line| line.from);
    lines
}

fn untimed(reply: &Value) -> Vec<Line> {
    let words = raw_text(&find(reply, "musicDescriptionShelfRenderer")["description"]);
    let rows = words.lines().map(str::trim);
    rows.filter(|row| !row.is_empty())
        .map(|row| Line::plain(0, row))
        .collect()
}

fn cue(cue: &Value) -> Option<Line> {
    let words = raw_text(&cue["cue"]);
    let words = words.trim_matches(|c: char| c.is_whitespace() || c == '♪');
    let from = milliseconds(&cue["startOffsetMs"])?;
    (!words.is_empty()).then(|| Line::plain(from, words))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_lyrics_tab() {
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/lyrics/youtube-music-lyrics-tab.json"
        );
        let reply = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        assert!(untimed(&reply).len() > 15);
        let phone = json!({ "model": { "timedLyricsData": [
            { "lyricLine": "two", "cueRange": { "startTimeMilliseconds": "2000" } },
            { "lyricLine": "one", "cueRange": { "startTimeMilliseconds": "900", "endTimeMilliseconds": "1500" } },
            { "lyricLine": " " },
        ]}});
        let lines = timed(&phone);
        assert_eq!((lines[0].from, lines[0].until), (900, Some(1500)));
        assert_eq!(lines[1].text, "two");
    }
}
