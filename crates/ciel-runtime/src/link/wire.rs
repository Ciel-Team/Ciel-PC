//! Songs and libraries as Ciel for Android writes them,
//! and the merge that only ever adds.

use std::collections::HashSet;

use ciel_core::{
    clock,
    connect::protocol::is_portable,
    model::{Item, Kind, Named, Track},
    youtube::seconds,
};
use serde_json::{Value, json};

use crate::own_library::{List, Own};

/// The phone's id and name for the liked songs, the one playlist this computer keeps.
const LIKED: &str = "liked";

fn word(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn named(name: String) -> Named {
    Named { name, id: None }
}

/// A song as the remote control sends it. A file on this computer goes with its id, which
/// means nothing elsewhere, so only `is_portable` ones are sent to be played.
pub fn song(track: &Track) -> Value {
    let artists: Vec<Value> = track
        .artists
        .iter()
        .map(|artist| json!({ "id": null, "name": artist.name }))
        .collect();
    json!({
        "id": track.video_id,
        "title": track.title,
        "duration": track.duration_sec.map_or(-1, |secs| secs.round() as i64),
        "thumbnailUrl": track.thumbnail.as_deref().filter(|url| url.starts_with("http")),
        "artists": artists,
    })
}

/// A remote control's song, if it is one that can be played here.
pub fn track(value: &Value) -> Option<Track> {
    let id = word(&value["id"]).filter(|id| is_portable(id))?;
    let artists = value["artists"].as_array().into_iter().flatten();
    Some(Track {
        video_id: id,
        title: word(&value["title"])?,
        artists: artists
            .filter_map(|a| word(&a["name"]))
            .map(named)
            .collect(),
        duration_sec: value["duration"].as_f64().filter(|secs| *secs > 0.0),
        thumbnail: word(&value["thumbnailUrl"]),
        ..Track::default()
    })
}

fn library_song(track: &Track) -> Value {
    let album = track.album.as_ref();
    json!({
        "videoId": track.video_id,
        "title": track.title,
        "artist": track.artist_line(),
        "thumbnailUrl": track.thumbnail.as_deref().filter(|url| url.starts_with("http")),
        "durationText": track.duration_sec.map(clock),
        "artistId": track.artists.first().and_then(|artist| artist.id.clone()),
        "albumId": album.and_then(|album| album.id.clone()),
        "albumName": album.map(|album| album.name.clone()),
    })
}

fn library_track(value: &Value) -> Option<Track> {
    let id = word(&value["videoId"]).filter(|id| is_portable(id))?;
    let album = word(&value["albumName"]).map(|name| Named {
        name,
        id: word(&value["albumId"]),
    });
    let artist = word(&value["artist"]).map(|name| Named {
        name,
        id: word(&value["artistId"]),
    });
    Some(Track {
        video_id: id,
        title: word(&value["title"])?,
        artists: artist.into_iter().collect(),
        album,
        duration_sec: value["durationText"].as_str().and_then(seconds),
        thumbnail: word(&value["thumbnailUrl"]),
        ..Track::default()
    })
}

fn shelf(item: &Item) -> Value {
    json!({
        "browseId": item.id,
        "title": item.title,
        "subtitle": item.subtitle,
        "thumbnailUrl": item.thumbnail,
    })
}

fn item(value: &Value, followed: bool) -> Option<Item> {
    let id = word(&value["browseId"])?;
    let kind = match () {
        () if followed => Kind::Artist,
        () if id.starts_with("MPRE") => Kind::Album,
        () => Kind::Playlist,
    };
    Some(Item {
        kind,
        id,
        title: word(&value["title"])?,
        subtitle: word(&value["subtitle"]).unwrap_or_default(),
        thumbnail: word(&value["thumbnailUrl"]),
        ..Item::default()
    })
}

/// This computer's library, for the other device to add to its own.
pub fn library(own: &Own, downloads: &[Track]) -> String {
    let songs = |tracks: &[Track]| -> Vec<Value> {
        tracks
            .iter()
            .filter(|track| is_portable(&track.video_id))
            .map(library_song)
            .collect()
    };
    let liked = songs(&own.liked);
    let mut playlists = vec![json!({ "id": LIKED, "title": "Liked songs", "songs": liked })];
    let kept = own.playlists.iter();
    playlists.extend(
        kept.map(|list| json!({ "id": list.id, "title": list.title, "songs": songs(&list.songs) })),
    );
    json!({
        "playlists": playlists,
        "saved": own.saved.iter().map(shelf).collect::<Vec<_>>(),
        "followed": own.followed.iter().map(shelf).collect::<Vec<_>>(),
        "downloads": songs(downloads),
    })
    .to_string()
}

fn add<T>(list: &mut Vec<T>, more: impl Iterator<Item = T>, key: impl Fn(&T) -> &str) {
    let mut held: HashSet<String> = list.iter().map(|one| key(one).to_owned()).collect();
    list.extend(more.filter(|one| held.insert(key(one).to_owned())));
}

/// Adds what the other device's library has and ours does not. False if it is not a
/// library.
pub fn merge(own: &mut Own, text: &str) -> bool {
    let Ok(theirs) = serde_json::from_str::<Value>(text) else {
        return false;
    };
    if !theirs["playlists"].is_array() && !theirs["saved"].is_array() {
        return false;
    }
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    for playlist in list(&theirs["playlists"]) {
        let songs = list(&playlist["songs"]);
        let songs = songs.iter().filter_map(library_track);
        match word(&playlist["id"]) {
            Some(id) if id == LIKED => add(&mut own.liked, songs, |track| &track.video_id),
            Some(id) => {
                let at = own.playlists.iter().position(|kept| kept.id == id);
                let at = at.unwrap_or_else(|| {
                    own.playlists.push(List {
                        id,
                        title: word(&playlist["title"]).unwrap_or_else(|| "Playlist".into()),
                        songs: Vec::new(),
                    });
                    own.playlists.len() - 1
                });
                own.playlists[at].fill(songs);
            }
            None => {}
        }
    }
    let saved = list(&theirs["saved"]);
    let saved = saved.iter().filter_map(|one| item(one, false));
    add(&mut own.saved, saved, |item| &item.id);
    let followed = list(&theirs["followed"]);
    let followed = followed.iter().filter_map(|one| item(one, true));
    add(&mut own.followed, followed, |item| &item.id);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn liked(id: &str) -> Track {
        Track {
            video_id: id.into(),
            title: "Song".into(),
            artists: vec![named("Someone".into())],
            duration_sec: Some(3725.0),
            ..Track::default()
        }
    }

    #[test]
    fn a_library_goes_over_and_comes_back_only_adding() {
        let own = Own {
            liked: vec![liked("dQw4w9WgXcQ"), liked("C:/a/file.mp3")],
            playlists: vec![List {
                id: "road".into(),
                title: "Road".into(),
                songs: vec![liked("9bZkp7q19f0")],
            }],
            ..Own::default()
        };
        let text = library(&own, &[]);
        assert!(text.contains(r#""durationText":"1:02:05""#));
        assert!(!text.contains("file.mp3"));
        let mut other = Own {
            liked: vec![liked("9bZkp7q19f0")],
            ..Own::default()
        };
        assert!(merge(&mut other, &text));
        assert!(merge(&mut other, &text));
        let ids: Vec<&str> = other.liked.iter().map(|t| t.video_id.as_str()).collect();
        assert_eq!(ids, ["9bZkp7q19f0", "dQw4w9WgXcQ"]);
        assert_eq!(other.liked[1].duration_sec, Some(3725.0));
        assert_eq!(other.playlists.len(), 1);
        assert_eq!(other.playlists[0].songs.len(), 1);
        assert!(!merge(&mut other, "[]"));
    }

    #[test]
    fn only_a_song_that_plays_here_is_taken() {
        let sent = song(&liked("dQw4w9WgXcQ"));
        assert_eq!(track(&sent).unwrap().duration_sec, Some(3725.0));
        assert!(track(&song(&liked("local:1"))).is_none());
    }
}
