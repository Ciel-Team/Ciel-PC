//! Ciel Canvas: short clips Ciel itself keeps for a song, its album or its artist.

use std::time::Duration;

use anyhow::{Result, anyhow};
use ureq::{Agent, Error::StatusCode};

use crate::model::Track;

const HOMES: [&str; 2] = [
    "https://listen.ciel.party",
    "https://ciel-listen-gateway.dimmhaze.workers.dev",
];
const PATIENCE: Duration = Duration::from_secs(30);
const MOST: u64 = 64 << 20;

/// The song first, then its album, then its first artist.
fn places(track: &Track) -> Vec<String> {
    let safe = |id: &&str| {
        let letters = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
        !id.is_empty() && id.len() <= 128 && id.bytes().all(letters)
    };
    let album = track.album.as_ref().and_then(|album| album.id.as_deref());
    let artist = track.artists.first().and_then(|one| one.id.as_deref());
    let song = Some(track.video_id.as_str()).filter(|id| id.len() == 11);
    [("song", song), ("album", album), ("artist", artist)]
        .into_iter()
        .filter_map(|(kind, id)| Some(format!("{kind}/{}", id.filter(safe)?)))
        .collect()
}

/// A moving cover at an address of its own, such as Spotify's Canvas.
pub fn at(address: &str) -> Result<Vec<u8>> {
    if !address.starts_with("https://") {
        return Err(anyhow!("a moving cover only comes over HTTPS"));
    }
    let config = Agent::config_builder().timeout_global(Some(PATIENCE));
    let agent: Agent = config.build().into();
    let mut answer = agent.get(address).call()?;
    Ok(answer.body_mut().with_config().limit(MOST).read_to_vec()?)
}

/// The clip for a song as an MP4, if Ciel has one.
pub fn clip(track: &Track) -> Result<Option<Vec<u8>>> {
    let config = Agent::config_builder().timeout_global(Some(PATIENCE));
    let agent: Agent = config.build().into();
    'places: for place in places(track) {
        let mut problem = anyhow!("nobody answered");
        for home in HOMES {
            match agent.get(format!("{home}/canvas/{place}.mp4")).call() {
                Ok(mut answer) => {
                    let body = answer.body_mut().with_config().limit(MOST);
                    return Ok(Some(body.read_to_vec()?));
                }
                Err(StatusCode(404)) => continue 'places,
                Err(why) => problem = why.into(),
            }
        }
        return Err(problem);
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use crate::model::{Named, Track};

    #[test]
    fn looks_for_the_song_then_the_album_then_the_artist() {
        let named = |id: &str| Named {
            id: Some(id.into()),
            name: String::new(),
        };
        let track = Track {
            video_id: "dQw4w9WgXcQ".into(),
            album: Some(named("MPREb_1")),
            artists: vec![named("UC-1"), named("UC-2")],
            ..Track::default()
        };
        let all = ["song/dQw4w9WgXcQ", "album/MPREb_1", "artist/UC-1"];
        assert_eq!(super::places(&track), all);
        let odd = Track {
            video_id: "../secret".into(),
            album: Some(named("a/b")),
            ..Track::default()
        };
        assert!(super::places(&odd).is_empty());
    }
}
