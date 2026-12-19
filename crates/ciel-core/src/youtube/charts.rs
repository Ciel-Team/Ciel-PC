//! Apple's public list of each country's most played songs, found on YouTube Music.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    YouTube,
    client::persist,
    details::plain,
    read::{list, string},
};
use crate::model::Track;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartSong {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub artwork: String,
}

impl YouTube {
    /// The twenty-five songs played most in a country.
    pub fn chart(&self, country: &str) -> Result<Vec<ChartSong>> {
        let url = format!(
            "https://rss.marketingtools.apple.com/api/v2/{}/music/most-played/25/songs.json",
            country.to_lowercase()
        );
        let reply: Value = persist(|| {
            let mut answer = self.agent.get(&url).call()?;
            answer.body_mut().read_json()
        })
        .context("this country’s chart is unavailable")?;
        Ok(read(&reply))
    }

    /// The same song on YouTube Music, by the same artist.
    /// shortcut: compares plain names; phase 5's matcher, which lyrics need too, takes over.
    pub fn chart_track(&self, song: &ChartSong) -> Result<Option<Track>> {
        let found = self.search_songs(&format!("{} {}", song.title, song.artist))?;
        Ok(found.into_iter().find(|track| is_same(song, track)))
    }
}

fn read(reply: &Value) -> Vec<ChartSong> {
    let rows = list(&reply["feed"]["results"]).iter();
    let songs = rows.filter_map(|row| {
        let artwork = string(&row["artworkUrl100"])?;
        Some(ChartSong {
            id: string(&row["id"])?,
            title: string(&row["name"])?,
            artist: string(&row["artistName"])?,
            artwork: artwork.replace("100x100bb", "600x600bb"),
        })
    });
    songs.collect()
}

fn is_same(song: &ChartSong, track: &Track) -> bool {
    // Without "(feat. …)", which the two services word differently.
    let core = |title: &str| plain(title.split(['(', '[']).next().unwrap_or(title));
    let artist = plain(&song.artist);
    let shares = |name: &str| artist.contains(name) || name.contains(&artist);
    core(&song.title) == core(&track.title)
        && track
            .artists
            .iter()
            .any(|named| shares(&plain(&named.name)))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::model::Named;

    #[test]
    fn reads_a_chart_and_knows_its_songs() {
        let cover = "https://is1-ssl.mzstatic.com/image/thumb/a/100x100bb.jpg";
        let row = json!({
            "id": "1", "name": "Hello (feat. Ann)", "artistName": "Zoé & Max", "artworkUrl100": cover,
        });
        let songs = read(&json!({ "feed": { "results": [row, { "id": "2" }] } }));
        assert_eq!(songs.len(), 1);
        assert!(songs[0].artwork.ends_with("600x600bb.jpg"));

        let track = |title: &str, artist: &str| Track {
            title: title.into(),
            artists: vec![Named {
                name: artist.into(),
                id: None,
            }],
            ..Track::default()
        };
        assert!(is_same(&songs[0], &track("Hello", "Zoe")));
        assert!(!is_same(&songs[0], &track("Hello", "Adele")));
        assert!(!is_same(&songs[0], &track("Hello Again", "Zoe")));
    }
}
