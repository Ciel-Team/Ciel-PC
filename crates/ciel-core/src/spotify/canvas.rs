//! A song's Canvas: the short looping video the artist added on Spotify.

use anyhow::Result;
use serde_json::{Value, json};

use super::{read, word};
use crate::{matching::Recording, model::Track};

/// The clip's address for a song, matched on Spotify as version 2 matches it, so that a cover or
/// a remix never lends its clip to the original. None when Spotify has none.
pub fn canvas(
    ask: impl Fn(&str, Value) -> Result<Value>,
    wanted: &Track,
) -> Result<Option<String>> {
    let recording = Recording {
        is_video: true,
        explicit: None,
        ..Recording::from(wanted)
    };
    let artist = wanted.artist_line();
    let album = recording.album.clone().unwrap_or_default();
    let search = |words: &[&str]| -> Result<Option<Track>> {
        let words: Vec<&str> = words
            .iter()
            .copied()
            .filter(|one| !one.is_empty())
            .collect();
        let asked = json!({
            "searchTerm": words.join(" "),
            "offset": 0,
            "limit": 10,
            "numberOfTopResults": 5,
            "includeAudiobooks": false,
            "includePreReleases": false,
            "includeAuthors": false,
        });
        let said = ask("searchTracks", asked)?;
        let rows = said["data"]["searchV2"]["tracksV2"]["items"].as_array();
        let found = rows.into_iter().flatten().filter_map(|row| {
            let song = &row["item"]["data"];
            read(word(&song["uri"])?, song)
        });
        Ok(recording.best(found.collect()))
    };
    let mut pick = search(&[&wanted.title, &artist, &album])?;
    if pick.is_none() && !album.is_empty() {
        pick = search(&[&wanted.title, &artist])?;
    }
    let Some(pick) = pick else {
        return Ok(None);
    };
    let said = ask("canvas", json!({ "trackUri": pick.video_id }))?;
    let url = word(&said["data"]["trackUnion"]["canvas"]["url"]);
    Ok(url.filter(|url| plays(url)).map(str::to_owned))
}

/// Canvases can also be still pictures, which the player doesn't show.
fn plays(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    url.starts_with("https://") && path.to_ascii_lowercase().ends_with(".mp4")
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::model::Named;

    fn hit(id: &str, title: &str) -> Value {
        json!({ "item": { "data": {
            "uri": format!("spotify:track:{id}"),
            "name": title,
            "artists": { "items": [{ "profile": { "name": "Queen" } }] },
            "albumOfTrack": { "name": "Jazz" },
            "duration": { "totalMilliseconds": 210_000 },
        } } })
    }

    fn wanted() -> Track {
        Track {
            video_id: "abcdefghijk".into(),
            title: "Don't Stop Me Now".into(),
            artists: vec![Named {
                name: "Queen".into(),
                id: None,
            }],
            album: Some(Named {
                name: "Jazz".into(),
                id: None,
            }),
            duration_sec: Some(210.0),
            ..Track::default()
        }
    }

    #[test]
    fn takes_the_clip_of_the_same_recording() {
        let asked = RefCell::new(Vec::new());
        let found = canvas(
            |operation, variables| {
                asked.borrow_mut().push(variables);
                Ok(match (operation, asked.borrow().len()) {
                    // With the album in the words, Spotify finds nothing.
                    ("searchTracks", 1) => json!({ "data": {} }),
                    ("searchTracks", _) => json!({ "data": { "searchV2": { "tracksV2": { "items": [
                        hit("remix", "Don't Stop Me Now - Remix"),
                        hit("same", "Don't Stop Me Now"),
                    ] } } } }),
                    _ => json!({ "data": { "trackUnion": { "canvas": {
                        "url": "https://canvaz.scdn.co/a.cnvs.mp4",
                    } } } }),
                })
            },
            &wanted(),
        );
        assert_eq!(
            found.unwrap().as_deref(),
            Some("https://canvaz.scdn.co/a.cnvs.mp4")
        );
        let asked = asked.into_inner();
        assert_eq!(asked[0]["searchTerm"], "Don't Stop Me Now Queen Jazz");
        assert_eq!(asked[1]["searchTerm"], "Don't Stop Me Now Queen");
        assert_eq!(asked[2]["trackUri"], "spotify:track:same");
    }

    #[test]
    fn a_still_picture_is_no_clip() {
        assert!(!plays("https://canvaz.scdn.co/a.jpg"));
        assert!(!plays("http://canvaz.scdn.co/a.mp4"));
        assert!(plays("https://canvaz.scdn.co/a.MP4?x=1"));
    }
}
