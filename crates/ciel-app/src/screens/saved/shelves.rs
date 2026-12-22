//! Local Music by album, artist and genre, and what was added lately.

use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::{LazyLock, Mutex, PoisonError},
    time::SystemTime,
};

use ciel_core::{downloads::songs_in, model::Track};

use super::{Entry, read};
use crate::Item;

/// The start of every Local Music page's address.
pub(super) const ROOT: &str = "/library/local";

#[derive(Debug, PartialEq)]
pub(super) enum Kind {
    Album,
    Artist,
    Genre,
}

#[derive(Debug, PartialEq)]
pub(super) enum View<'a> {
    Songs,
    /// The newest first.
    Added,
    /// A card for each album, artist or genre.
    All(Kind),
    /// One of them: its songs.
    One(Kind, &'a str),
}

pub(super) fn view(page: &str) -> Option<View<'_>> {
    Some(match page.strip_prefix(ROOT)? {
        "" => View::Songs,
        "/added" => View::Added,
        "/albums" => View::All(Kind::Album),
        "/artists" => View::All(Kind::Artist),
        "/genres" => View::All(Kind::Genre),
        rest => {
            // The name is all that is left, slashes and all.
            let (kind, name) = rest.strip_prefix('/')?.split_once('/')?;
            let kind = match kind {
                "album" => Kind::Album,
                "artist" => Kind::Artist,
                "genre" => Kind::Genre,
                _ => return None,
            };
            View::One(kind, name)
        }
    })
}

/// A song, and when its file was put here.
pub(super) type Dated = (SystemTime, Entry);

/// Every song in the folders. A file is read once, and again only when it changes.
pub(super) fn entries(folders: &[PathBuf]) -> Vec<Dated> {
    type Read = BTreeMap<PathBuf, (SystemTime, Dated)>;
    static READ: LazyLock<Mutex<Read>> = LazyLock::new(Mutex::default);
    let mut before = READ.lock().unwrap_or_else(PoisonError::into_inner);
    let files = folders.iter().flat_map(|folder| songs_in(folder));
    files
        .map(|path| {
            let about = fs::metadata(&path).ok();
            let changed = about.as_ref().and_then(|about| about.modified().ok());
            let changed = changed.unwrap_or(SystemTime::UNIX_EPOCH);
            if let Some((then, kept)) = before.get(&path)
                && *then == changed
            {
                return kept.clone();
            }
            let added = about.and_then(|about| about.created().ok());
            let fresh = (added.unwrap_or(changed), read(&path));
            before.insert(path, (changed, fresh.clone()));
            fresh
        })
        .collect()
}

/// The names a song goes under.
fn names<'a>(entry: &'a Entry, kind: &Kind) -> Vec<&'a str> {
    match kind {
        Kind::Album => entry.tags.album.as_deref().into_iter().collect(),
        Kind::Genre => entry.tags.genre.as_deref().into_iter().collect(),
        Kind::Artist => entry.track.artists.iter().map(|a| &*a.name).collect(),
    }
}

/// The songs a page lists: all of them, the newest first, or one album's, artist's or
/// genre's. A page of cards lists none.
pub(super) fn songs(mut entries: Vec<Dated>, view: &View<'_>) -> Vec<Track> {
    match view {
        View::Songs => {}
        View::Added => entries.sort_by_key(|(added, _)| std::cmp::Reverse(*added)),
        View::All(_) => entries.clear(),
        View::One(kind, name) => {
            entries.retain(|(_, entry)| names(entry, kind).contains(name));
            if *kind == Kind::Album {
                entries.sort_by_key(|(_, entry)| entry.tags.number.unwrap_or(u32::MAX));
            }
        }
    }
    entries.into_iter().map(|(_, entry)| entry.track).collect()
}

/// A card for each name, in alphabetical order.
/// shortcut: albums of the same name share a card; key them by album artist when that bites.
pub(super) fn cards(entries: &[Dated], kind: &Kind) -> Vec<Item> {
    let mut found: BTreeMap<(String, &str), Vec<&Entry>> = BTreeMap::new();
    for (_, entry) in entries {
        for name in names(entry, kind) {
            let songs = found.entry((name.to_lowercase(), name)).or_default();
            songs.push(entry);
        }
    }
    let word = match kind {
        Kind::Album => "album",
        Kind::Artist => "artist",
        Kind::Genre => "genre",
    };
    found
        .into_iter()
        .map(|((_, name), songs)| {
            let by = songs[0].track.artist_line();
            let art = songs
                .iter()
                .find_map(|entry| entry.track.thumbnail.as_deref());
            let detail = match (kind, songs.len()) {
                (Kind::Album, _) => songs[0].tags.album_artist.clone().unwrap_or(by),
                (_, 1) => "1 song".into(),
                (_, count) => format!("{count} songs"),
            };
            Item {
                // With the id, the address the card opens.
                kind: format!("library/local/{word}").into(),
                id: name.into(),
                title: name.into(),
                detail: detail.into(),
                art: art.unwrap_or_default().into(),
                ..Item::default()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ciel_audio::Tags;

    use super::*;
    use crate::screens::saved::track_of;

    fn song(age: u64, file: &str, album: &str, number: u32, genre: &str) -> Dated {
        let path = PathBuf::from(file);
        let tags = Tags {
            album: Some(album.into()),
            number: Some(number),
            genre: Some(genre.into()),
            ..Tags::default()
        };
        let entry = Entry {
            track: track_of(&path, &tags),
            path,
            tags,
        };
        (SystemTime::UNIX_EPOCH + Duration::from_secs(age), entry)
    }

    fn titles(tracks: Vec<Track>) -> Vec<String> {
        tracks.into_iter().map(|track| track.title).collect()
    }

    #[test]
    fn pages_group_and_order_the_songs() {
        let shelf = vec![
            song(1, "A, B - Two.flac", "Tides", 2, "Pop"),
            song(3, "B - One.flac", "Tides", 1, "Rock"),
            song(2, "c - Three.flac", "ashore", 1, "Pop"),
        ];
        let listed = |page| titles(songs(shelf.clone(), &view(page).unwrap()));
        assert_eq!(listed("/library/local/added"), ["One", "Three", "Two"]);
        assert_eq!(listed("/library/local/album/Tides"), ["One", "Two"]);
        assert_eq!(listed("/library/local/artist/B"), ["Two", "One"]);
        assert_eq!(listed("/library/local/genre/Pop"), ["Two", "Three"]);
        assert!(listed("/library/local/albums").is_empty());
        let albums: Vec<String> = cards(&shelf, &Kind::Album)
            .iter()
            .map(|card| card.title.to_string())
            .collect();
        assert_eq!(albums, ["ashore", "Tides"]);
        assert_eq!(cards(&shelf, &Kind::Artist)[1].detail, "2 songs");
        assert_eq!(
            view("/library/local/album/AC/DC"),
            Some(View::One(Kind::Album, "AC/DC"))
        );
        assert_eq!(view("/library/downloads"), None);
    }
}
