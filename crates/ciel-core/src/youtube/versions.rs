//! A song and its music video: which of the two a track is, and the other one.

use std::collections::BTreeSet;

use anyhow::Result;
use serde_json::{Value, json};

use super::{
    YouTube,
    details::plain,
    panel::{cut_track, cuts, is_music_video, rows},
    read::list,
};
use crate::model::Track;

/// Words that make a title a different take, so both must have them or neither.
const TAKES: [&str; 19] = [
    "remix",
    "live",
    "acoustic",
    "instrumental",
    "karaoke",
    "cover",
    "demo",
    "sped",
    "slowed",
    "nightcore",
    "reverb",
    "acapella",
    "unplugged",
    "mashup",
    "concert",
    "session",
    "orchestral",
    "extended",
    "reprise",
];

/// A part both versions share, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    pub from: f64,
    pub to: f64,
    pub length: f64,
}

/// The other version of a track. YouTube says which parts line up when it pairs the two.
#[derive(Clone, Debug)]
pub struct Version {
    pub track: Track,
    pub shared: Vec<Stretch>,
}

impl Version {
    /// Where a moment of the track is in this version. Between shared parts, such as a
    /// video's intro, it is where the music picks up again.
    pub fn landing(&self, at: f64) -> f64 {
        for part in &self.shared {
            if at < part.from + part.length {
                return part.to + (at - part.from).max(0.0);
            }
        }
        self.shared.last().map_or(at, |part| part.to + part.length)
    }
}

impl YouTube {
    /// Whether the track is a music video rather than the song itself.
    pub fn is_video(&self, id: &str) -> Result<bool> {
        Ok(read(id, &self.call("next", json!({ "videoId": id }))?).0)
    }

    /// The song of a video or the video of a song: YouTube's own pair, else the best found.
    pub fn other_version(&self, track: &Track) -> Result<Option<Version>> {
        let reply = self.call("next", json!({ "videoId": track.video_id }))?;
        let (is_video, pair) = read(&track.video_id, &reply);
        if pair.is_some() {
            return Ok(pair);
        }
        let artist = track.artist_line();
        if artist.is_empty() {
            // Any song of the same name would match.
            return Ok(None);
        }
        let words = format!("{} {artist}", track.title);
        let found = match is_video {
            true => self.search_songs(&words)?,
            false => self.search_videos(&words)?,
        };
        let other = found.into_iter().find(|other| {
            other.video_id != track.video_id && same_recording(&track.title, &artist, other)
        });
        Ok(other.map(|track| Version {
            track,
            shared: Vec::new(),
        }))
    }
}

/// Whether the track is a video, and its pair. The pair comes either way round.
fn read(id: &str, reply: &Value) -> (bool, Option<Version>) {
    let rows = rows(reply);
    let is_video = rows
        .iter()
        .flat_map(cuts)
        .find(|cut| cut["videoId"] == id)
        .is_some_and(is_music_video);
    let pair = rows.iter().find_map(|row| {
        let pair = &row["playlistPanelVideoWrapperRenderer"];
        let first = &pair["primaryRenderer"]["playlistPanelVideoRenderer"];
        list(&pair["counterpart"]).iter().find_map(|holder| {
            let second = &holder["counterpartRenderer"]["playlistPanelVideoRenderer"];
            let (other, turned) = match () {
                () if first["videoId"] == id => (second, false),
                () if second["videoId"] == id => (first, true),
                () => return None,
            };
            Some(Version {
                track: cut_track(other)?,
                shared: shared(holder, turned),
            })
        })
    });
    (is_video, pair)
}

fn shared(holder: &Value, turned: bool) -> Vec<Stretch> {
    // YouTube writes these numbers as text, or not.
    let seconds = |value: &Value| {
        let number = value.as_f64().or_else(|| value.as_str()?.parse().ok())?;
        Some(number / 1000.0)
    };
    let parts = list(&holder["segmentMap"]["segment"]).iter();
    let mut parts: Vec<Stretch> = parts
        .filter_map(|part| {
            let first = seconds(&part["primaryVideoStartTimeMilliseconds"])?;
            let second = seconds(&part["counterpartVideoStartTimeMilliseconds"])?;
            let (from, to) = if turned {
                (second, first)
            } else {
                (first, second)
            };
            let length = seconds(&part["durationMilliseconds"]).filter(|length| *length > 0.0)?;
            Some(Stretch { from, to, length })
        })
        .collect();
    parts.sort_by(|a, b| a.from.total_cmp(&b.from));
    parts
}

/// Whether a found track is the same recording: its name, its take and one of its artists.
/// shortcut: compares plain names; phase 5's matcher, which lyrics need too, takes over.
pub(super) fn same_recording(title: &str, artist: &str, found: &Track) -> bool {
    let artist = plain(artist);
    let shares = |name: &str| artist.contains(name) || name.contains(&artist);
    let credited = found.artists.iter().any(|one| shares(&plain(&one.name)));
    let theirs = plain(&found.artist_line());
    credited && bare(title, &artist) == bare(&found.title, &theirs)
}

/// A title without its artist and its extras, and the takes it names.
fn bare(title: &str, artist: &str) -> (String, BTreeSet<&'static str>) {
    let title = plain(title);
    // Videos are often called "Artist - Title (Official Video)".
    let title = match title.split_once(" - ") {
        Some((head, tail)) if artist.contains(head) || head.contains(artist) => tail,
        _ => &title,
    };
    let words = title.split(|c: char| !c.is_alphanumeric());
    let takes = words.filter_map(|word| TAKES.into_iter().find(|take| *take == word));
    let takes = takes.collect();
    let mut core = title.split(['(', '[', '|']).next().unwrap_or(title);
    for extra in [" - ", " feat", " ft.", " ft "] {
        core = core.split(extra).next().unwrap_or(core);
    }
    (
        core.chars().filter(|c| c.is_alphanumeric()).collect(),
        takes,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Named;

    fn cut(id: &str, kind: &str) -> Value {
        json!({ "playlistPanelVideoRenderer": {
            "videoId": id,
            "title": { "runs": [{ "text": "Creep" }] },
            "navigationEndpoint": { "watchEndpoint": { "watchEndpointMusicSupportedConfigs": {
                "watchEndpointMusicConfig": { "musicVideoType": kind },
            }}},
        }})
    }

    /// A video that opens with twelve seconds the song doesn't have.
    fn reply() -> Value {
        json!({ "contents": { "playlistPanelRenderer": { "contents": [{
            "playlistPanelVideoWrapperRenderer": {
                "primaryRenderer": cut("video", "MUSIC_VIDEO_TYPE_OMV"),
                "counterpart": [{
                    "counterpartRenderer": cut("song", "MUSIC_VIDEO_TYPE_ATV"),
                    "segmentMap": { "segment": [{
                        "primaryVideoStartTimeMilliseconds": "12000",
                        "counterpartVideoStartTimeMilliseconds": 0,
                        "durationMilliseconds": "200000",
                    }]},
                }],
            },
        }]}}})
    }

    #[test]
    fn pairs_a_song_with_its_video_either_way() {
        let (is_video, pair) = read("video", &reply());
        let song = pair.unwrap();
        assert!(is_video && song.track.video_id == "song");
        // In the intro, after it, and past the end.
        let landings = [5.0, 42.0, 999.0].map(|at| song.landing(at));
        assert_eq!(landings, [0.0, 30.0, 200.0]);

        let (is_video, pair) = read("song", &reply());
        let video = pair.unwrap();
        assert!(!is_video && video.track.video_id == "video");
        assert_eq!(video.landing(30.0), 42.0);
        assert!(read("another", &reply()).1.is_none());
    }

    #[test]
    fn without_a_map_the_moment_stays() {
        let found = Version {
            track: Track::default(),
            shared: Vec::new(),
        };
        assert_eq!(found.landing(61.5), 61.5);
    }

    #[test]
    fn knows_the_same_recording() {
        let found = |title: &str, artist: &str| Track {
            title: title.into(),
            artists: vec![Named {
                name: artist.into(),
                id: None,
            }],
            ..Track::default()
        };
        let same = |title, artist| same_recording("Creep", "Radiohead", &found(title, artist));
        assert!(same("Radiohead - Creep (Official Video)", "Radiohead"));
        assert!(same("Creep", "Radiohead"));
        assert!(!same("Creep (Live)", "Radiohead"));
        assert!(!same("Creep", "Stone Temple Pilots"));
        assert!(!same("Karma Police", "Radiohead"));
        let long = "Go Easy (from GTAVI: The Album)";
        assert!(same_recording(long, "Zoé", &found("Zoe - Go Easy", "Zoe")));
    }
}
