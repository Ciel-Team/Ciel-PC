//! The user's own Spotify playlists, read the way Spotify's web player does. The web
//! player, signed in by the user, does the requests; this only knows what to ask.

mod canvas;

pub use canvas::canvas;

use anyhow::{Context, Result};
use serde_json::{Value, json};

use crate::{
    model::{Item, Kind, ListPage, Named, Track},
    youtube::Part,
};

/// Starts the id of a song or playlist that is still Spotify's, as Spotify writes them.
pub const MARK: &str = "spotify:";
/// Liked Songs, which Spotify doesn't count as a playlist.
const LIKED: &str = "liked";
const LIKED_COVER: &str = "https://misc.scdn.co/liked-songs/liked-songs-640.png";
const CARDS: u64 = 50;
const ROWS: u64 = 100;

/// Spotify sees nobody signed in.
#[derive(Debug, thiserror::Error)]
#[error("Sign in to Spotify again")]
pub struct SignedOut;

/// The account's name.
pub fn name(ask: impl Fn(&str, Value) -> Result<Value>) -> Result<String> {
    let said = ask("profileAttributes", json!({}))?;
    let profile = &said["data"]["me"]["profile"];
    let name = word(&profile["name"]).or(word(&profile["username"]));
    Ok(name.ok_or(SignedOut)?.to_owned())
}

/// Liked Songs, then every playlist.
pub fn playlists(ask: impl Fn(&str, Value) -> Result<Value>) -> Result<Vec<Item>> {
    let mut found = vec![card(LIKED, "Liked Songs", "Spotify", Some(LIKED_COVER))];
    let mut from = 0;
    loop {
        let asked = json!({
            "filters": ["Playlists"],
            "order": null,
            "textFilter": "",
            "features": ["LIKED_SONGS", "YOUR_EPISODES_V2", "PRERELEASES", "EVENTS"],
            "limit": CARDS,
            "offset": from,
            "flatten": true,
            "expandedFolders": [],
            "folderUri": null,
            "includeFoldersWhenFlattening": false,
        });
        let said = ask("libraryV3", asked)?;
        let library = &said["data"]["me"]["libraryV3"];
        let rows = library["items"].as_array().ok_or(SignedOut)?;
        found.extend(rows.iter().filter_map(playlist_card));
        from += rows.len() as u64;
        if rows.is_empty() || from >= library["totalCount"].as_u64().unwrap_or(0) {
            return Ok(found);
        }
    }
}

/// A playlist with its first songs.
pub fn playlist(ask: impl Fn(&str, Value) -> Result<Value>, id: &str) -> Result<Part<ListPage>> {
    let said = ask_songs(&ask, id, 0)?;
    let (songs, total) = songs(id, 0, &said)?;
    let about = &said["data"]["playlistV2"];
    let liked = id == LIKED;
    let name = if liked { "Liked Songs" } else { "Playlist" };
    let cover = widest(&about["images"]["items"][0]["sources"]);
    let owner = word(&about["ownerV2"]["data"]["name"]);
    let page = ListPage {
        owned: false,
        id: format!("{MARK}{id}"),
        title: word(&about["name"]).unwrap_or(name).to_owned(),
        subtitle: "Spotify Playlist".into(),
        meta: match total {
            1 => "1 song".into(),
            _ => format!("{total} songs"),
        },
        description: None,
        thumbnail: cover.or(liked.then_some(LIKED_COVER)).map(str::to_owned),
        artists: owner.map(named).into_iter().collect(),
        explicit: false,
        library: None,
        tracks: songs.data,
        playlist_id: None,
        more: Vec::new(),
    };
    Ok(Part {
        data: page,
        next: songs.next,
    })
}

/// The songs after those, from the `next` of the part before.
pub fn more(ask: impl Fn(&str, Value) -> Result<Value>, next: &str) -> Result<Part<Vec<Track>>> {
    let parts = next.strip_prefix(MARK).and_then(|it| it.rsplit_once(':'));
    let (id, from) = parts.context("not a part of a Spotify playlist")?;
    let from = from.parse()?;
    Ok(songs(id, from, &ask_songs(&ask, id, from)?)?.0)
}

fn ask_songs(ask: impl Fn(&str, Value) -> Result<Value>, id: &str, from: u64) -> Result<Value> {
    if id == LIKED {
        return ask(
            "fetchLibraryTracks",
            json!({ "offset": from, "limit": ROWS }),
        );
    }
    let asked = json!({
        "uri": format!("spotify:playlist:{id}"),
        "offset": from,
        "limit": ROWS,
        "enableWatchFeedEntrypoint": false,
    });
    ask("fetchPlaylist", asked)
}

/// Those in an answer, and how many the whole playlist has.
fn songs(id: &str, from: u64, said: &Value) -> Result<(Part<Vec<Track>>, u64)> {
    let page = match id {
        LIKED => &said["data"]["me"]["library"]["tracks"],
        _ => &said["data"]["playlistV2"]["content"],
    };
    let rows = match page["items"].as_array() {
        Some(rows) => rows,
        None if id == LIKED => return Err(SignedOut.into()),
        None => anyhow::bail!("Spotify didn’t give this playlist"),
    };
    let total = page["totalCount"].as_u64().unwrap_or(0);
    let next = from + rows.len() as u64;
    let more = !rows.is_empty() && next < total;
    let part = Part {
        data: rows.iter().filter_map(track).collect(),
        next: more.then(|| format!("{MARK}{id}:{next}")),
    };
    Ok((part, total))
}

/// Where a playlist is on Spotify, from its id here.
pub fn web_address(id: &str) -> Option<String> {
    Some(match id.strip_prefix(MARK)? {
        LIKED => "https://open.spotify.com/collection/tracks".into(),
        id => format!("https://open.spotify.com/playlist/{id}"),
    })
}

fn word(value: &Value) -> Option<&str> {
    value.as_str().filter(|text| !text.trim().is_empty())
}

fn named(name: &str) -> Named {
    Named {
        name: name.to_owned(),
        id: None,
    }
}

/// Spotify lists a picture's sizes in no fixed order.
fn widest(sources: &Value) -> Option<&str> {
    let sources = sources.as_array()?.iter();
    word(&sources.max_by_key(|it| it["width"].as_u64())?["url"])
}

fn card(id: &str, title: &str, subtitle: &str, thumbnail: Option<&str>) -> Item {
    Item {
        kind: Kind::Playlist,
        id: id.into(),
        title: title.into(),
        subtitle: subtitle.into(),
        artists: Vec::new(),
        album: None,
        thumbnail: thumbnail.map(str::to_owned),
        wide: false,
        duration_sec: None,
        explicit: false,
    }
}

fn playlist_card(row: &Value) -> Option<Item> {
    let data = &row["item"]["data"];
    if data["__typename"] != "Playlist" {
        return None;
    }
    let (_, id) = word(&row["item"]["_uri"])?.rsplit_once(':')?;
    let owner = word(&data["ownerV2"]["data"]["name"]).unwrap_or("Spotify");
    let cover = widest(&data["images"]["items"][0]["sources"]);
    Some(card(id, word(&data["name"])?, owner, cover))
}

/// Podcasts have no artists, so they are left out.
fn track(row: &Value) -> Option<Track> {
    // A playlist's row, or one of Liked Songs.
    let outer = match row["itemV2"].is_object() {
        true => &row["itemV2"],
        false => &row["track"],
    };
    let song = &outer["data"];
    read(word(&outer["_uri"]).or(word(&song["uri"]))?, song)
}

/// A song as Spotify describes it, wherever it does.
fn read(id: &str, song: &Value) -> Option<Track> {
    let artists = song["artists"]["items"].as_array()?.iter();
    let artists = artists.filter_map(|one| word(&one["profile"]["name"]).map(named));
    let album = &song["albumOfTrack"];
    let lasts = |key: &str| song[key]["totalMilliseconds"].as_f64();
    let lasts = lasts("trackDuration").or(lasts("duration"));
    Some(Track {
        video_id: Some(id).filter(|id| id.starts_with(MARK))?.to_owned(),
        title: word(&song["name"])?.to_owned(),
        artists: artists.collect(),
        album: word(&album["name"]).map(named),
        duration_sec: lasts.map(|ms| ms / 1000.0),
        explicit: song["contentRating"]["label"] == "EXPLICIT",
        thumbnail: widest(&album["coverArt"]["sources"]).map(str::to_owned),
        ..Track::default()
    })
}

#[cfg(test)]
mod tests;
