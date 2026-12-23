//! Imports another music player's library: the SQLite file (or a backup zip holding one)
//! of Metrolist, InnerTune, OuterTune, ViMusic, RiMusic and similar apps, which all store
//! YouTube Music ids. Plays go into the listening history; playlists and liked songs come
//! back as lists of ids.

use std::{collections::HashMap, io::Read, path::Path};

use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OpenFlags};

use crate::{
    model::{Named, Track},
    replay::Session,
};

#[derive(Debug, Default)]
pub struct Library {
    pub sessions: Vec<Session>,
    /// Each playlist's name and its songs, in order.
    pub playlists: Vec<(String, Vec<String>)>,
    pub liked: Vec<String>,
    /// What the file knows about each song, for playlists kept on this computer.
    pub songs: HashMap<String, Track>,
}

struct Song {
    title: String,
    artist: String,
    album: Option<String>,
    album_id: Option<String>,
    art: Option<String>,
}

/// Reads the library in `bytes`: the database itself, or a zip with a `.db` inside.
pub fn read(bytes: &[u8], scratch: &Path) -> Result<Library> {
    let database = if bytes.starts_with(b"PK") {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
        let name = zip
            .file_names()
            .filter_map(Result::ok)
            .find(|name| name.to_lowercase().ends_with(".db"))
            .map(|name| name.into_owned())
            .context("there’s no music library in that backup")?;
        let mut inner = Vec::new();
        zip.by_name(&name)?.read_to_end(&mut inner)?;
        inner
    } else {
        bytes.to_vec()
    };
    ensure!(
        database.starts_with(b"SQLite format 3\0"),
        "that file isn’t a music player’s library"
    );
    // SQLite opens files, so the library is read from a copy of its own.
    let file = scratch.join(format!("ciel-player-import-{}.db", std::process::id()));
    std::fs::write(&file, &database)?;
    let read = Connection::open_with_flags(&file, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(anyhow::Error::from)
        .and_then(|db| library(&db));
    let _ = std::fs::remove_file(&file);
    read
}

fn library(db: &Connection) -> Result<Library> {
    let tables = strings(
        db,
        "SELECT lower(name) FROM sqlite_master WHERE type='table'",
        [],
    )?;
    ensure!(
        tables.iter().any(|t| t == "song"),
        "that isn’t a music player’s library"
    );
    let columns = columns(db, "song")?;
    let songs = songs(db, &columns, &tables)?;
    let mut found = Library::default();
    let map = ["playlist_song_map", "songplaylistmap"]
        .into_iter()
        .find(|t| tables.iter().any(|x| x == t));
    if let (true, Some(map)) = (tables.iter().any(|t| t == "playlist"), map) {
        let order = if columns_of(db, map).contains(&"position".into()) {
            "ORDER BY position"
        } else {
            ""
        };
        let lists: Vec<(String, String)> = db
            .prepare("SELECT id, name FROM playlist")?
            .query_map([], |row| Ok((text(row, 0), text(row, 1))))?
            .collect::<rusqlite::Result<_>>()?;
        for (id, name) in lists
            .into_iter()
            .filter(|(_, name)| !name.trim().is_empty())
        {
            let sql = format!("SELECT songId FROM {map} WHERE playlistId = ?1 {order}");
            let ids = strings(db, &sql, [&id])?;
            let ids: Vec<String> = ids
                .into_iter()
                .filter(|id| songs.contains_key(id))
                .collect();
            if !ids.is_empty() {
                found.playlists.push((name, ids));
            }
        }
    }
    let liked = if columns.iter().any(|c| c == "liked") {
        Some("liked = 1")
    } else if columns.iter().any(|c| c == "likedat") {
        Some("likedAt IS NOT NULL")
    } else {
        None
    };
    if let Some(liked) = liked {
        found.liked = strings(db, &format!("SELECT id FROM song WHERE {liked}"), [])?;
    }
    if tables.iter().any(|t| t == "event") {
        let time = if columns_of(db, "event").contains(&"playtime".into()) {
            "playTime"
        } else {
            "0"
        };
        let sql = format!("SELECT id, songId, timestamp, {time} FROM event ORDER BY timestamp");
        let mut query = db.prepare(&sql)?;
        let rows = query.query_map([], |row| {
            Ok((
                text(row, 0),
                text(row, 1),
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })?;
        for (id, song_id, at, ms) in rows.flatten() {
            let Some(song) = songs.get(&song_id).filter(|_| at > 0) else {
                continue;
            };
            found.sessions.push(Session {
                id: format!("import-{id}-{at}"),
                video_id: song_id,
                title: song.title.clone(),
                artist: song.artist.clone(),
                artist_id: None,
                album: song.album.clone(),
                album_id: song.album_id.clone(),
                artwork: song.art.clone(),
                duration_sec: 0.0,
                started_at: at,
                listened_ms: ms.max(0) as u64,
                counted: true,
            });
        }
    }
    found.songs = songs
        .into_iter()
        .map(|(id, song)| {
            let artists = match song.artist.is_empty() {
                true => Vec::new(),
                false => vec![Named {
                    name: song.artist,
                    id: None,
                }],
            };
            let track = Track {
                video_id: id.clone(),
                title: song.title,
                artists,
                thumbnail: song.art,
                ..Track::default()
            };
            (id, track)
        })
        .collect();
    Ok(found)
}

fn songs(db: &Connection, columns: &[String], tables: &[String]) -> Result<HashMap<String, Song>> {
    let has = |name: &str| columns.iter().any(|c| c == name);
    let has_table = |name: &str| tables.iter().any(|t| t == name);
    // Newer apps keep the artists in a table of their own.
    let mut credits: HashMap<String, Vec<String>> = HashMap::new();
    if !has("artiststext") && has_table("song_artist_map") && has_table("artist") {
        let order = if columns_of(db, "song_artist_map").contains(&"position".into()) {
            "ORDER BY m.position"
        } else {
            ""
        };
        let sql = format!(
            "SELECT m.songId, a.name FROM song_artist_map m JOIN artist a ON a.id = m.artistId {order}"
        );
        let mut query = db.prepare(&sql)?;
        for (song, name) in query
            .query_map([], |row| Ok((text(row, 0), text(row, 1))))?
            .flatten()
        {
            if !name.trim().is_empty() {
                credits.entry(song).or_default().push(name);
            }
        }
    }
    let pick = |name: &str, column: &'static str| -> &'static str {
        if has(name) { column } else { "NULL" }
    };
    let sql = format!(
        "SELECT id, title, {}, {}, {}, {} FROM song",
        pick("artiststext", "artistsText"),
        pick("thumbnailurl", "thumbnailUrl"),
        pick("albumname", "albumName"),
        pick("albumid", "albumId"),
    );
    let mut query = db.prepare(&sql)?;
    let rows = query.query_map([], |row| {
        let maybe = |at| {
            row.get::<_, Option<String>>(at)
                .ok()
                .flatten()
                .filter(|s| !s.is_empty())
        };
        Ok((
            text(row, 0),
            text(row, 1),
            maybe(2),
            maybe(3),
            maybe(4),
            maybe(5),
        ))
    })?;
    let mut songs = HashMap::new();
    for (id, title, artist, art, album, album_id) in rows.flatten() {
        if id.trim().is_empty() {
            continue;
        }
        let artist = artist.or_else(|| credits.get(&id).map(|names| names.join(", ")));
        let song = Song {
            title,
            artist: artist.unwrap_or_default(),
            album,
            album_id,
            art,
        };
        songs.insert(id, song);
    }
    Ok(songs)
}

fn text(row: &rusqlite::Row, at: usize) -> String {
    row.get::<_, Option<String>>(at)
        .ok()
        .flatten()
        .unwrap_or_default()
}

fn strings<P: rusqlite::Params>(db: &Connection, sql: &str, params: P) -> Result<Vec<String>> {
    let mut query = db.prepare(sql)?;
    let rows = query.query_map(params, |row| Ok(text(row, 0)))?;
    Ok(rows.flatten().collect())
}

/// A table's columns, in lower case.
fn columns(db: &Connection, table: &str) -> Result<Vec<String>> {
    let sql = format!("SELECT lower(name) FROM pragma_table_info('{table}')");
    strings(db, &sql, [])
}

fn columns_of(db: &Connection, table: &str) -> Vec<String> {
    columns(db, table).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_metrolist_style_library() {
        let folder = std::env::temp_dir().join(format!("ciel-players-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("song.db");
        let db = Connection::open(&file).unwrap();
        db.execute_batch(
            "CREATE TABLE song (id TEXT, title TEXT, albumName TEXT, thumbnailUrl TEXT, liked INT);
             CREATE TABLE artist (id TEXT, name TEXT);
             CREATE TABLE song_artist_map (songId TEXT, artistId TEXT, position INT);
             CREATE TABLE playlist (id TEXT, name TEXT);
             CREATE TABLE playlist_song_map (playlistId TEXT, songId TEXT, position INT);
             CREATE TABLE event (id INT, songId TEXT, timestamp INT, playTime INT);
             INSERT INTO song VALUES ('a', 'Let Down', 'OK Computer', NULL, 1), ('b', 'Nude', NULL, NULL, 0);
             INSERT INTO artist VALUES ('r', 'Radiohead');
             INSERT INTO song_artist_map VALUES ('a', 'r', 0);
             INSERT INTO playlist VALUES ('p', 'Drive');
             INSERT INTO playlist_song_map VALUES ('p', 'b', 1), ('p', 'a', 0), ('p', 'gone', 2);
             INSERT INTO event VALUES (1, 'a', 1700000000000, 200000), (2, 'missing', 5, 5);",
        )
        .unwrap();
        drop(db);
        let library = read(&std::fs::read(&file).unwrap(), &folder).unwrap();
        assert_eq!(
            library.playlists,
            [("Drive".into(), vec!["a".into(), "b".into()])]
        );
        assert_eq!(library.liked, ["a"]);
        assert_eq!(library.songs["a"].artist_line(), "Radiohead");
        assert_eq!(library.sessions.len(), 1);
        let heard = &library.sessions[0];
        assert_eq!(
            (heard.artist.as_str(), heard.album.as_deref()),
            ("Radiohead", Some("OK Computer"))
        );
        assert!(read(b"not a library", &folder).is_err());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
