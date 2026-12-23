//! Songs on this computer: downloads and Local Music. Their id is the YouTube id for a
//! download that has one, otherwise `file:` and the path.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, PoisonError},
};

use ciel_audio::Tags;
use ciel_core::model::{Named, Track};

const FILE: &str = "file:";
/// What a download's comment tag starts with, ahead of its YouTube id.
pub const ADDRESS: &str = "https://music.youtube.com/watch?v=";

static KNOWN: LazyLock<Mutex<HashMap<String, PathBuf>>> = LazyLock::new(Mutex::default);

pub fn id_of(path: &std::path::Path) -> String {
    format!("{FILE}{}", path.display())
}

pub fn is_file(id: &str) -> bool {
    id.starts_with(FILE)
}

/// Whether YouTube knows the song: not a file, add-on or Spotify song.
pub fn is_youtube(id: &str) -> bool {
    let others = [FILE, ciel_core::addons::MARK, ciel_core::spotify::MARK];
    !others.iter().any(|mark| id.starts_with(mark))
}

/// The kinds of file Ciel plays.
pub const SOUND: [&str; 9] = [
    "mp3", "m4a", "flac", "ogg", "opus", "wav", "aac", "aiff", "mka",
];

/// The arguments that are sound files on this computer, such as those opened with Ciel.
pub fn sound_files(args: &[String]) -> Vec<PathBuf> {
    args.iter()
        .map(PathBuf::from)
        .filter(|path| {
            let kind = path.extension().and_then(|e| e.to_str());
            kind.is_some_and(|k| SOUND.iter().any(|s| k.eq_ignore_ascii_case(s))) && path.is_file()
        })
        .collect()
}

/// A file as a song, from its tags and its name.
pub fn track_of(path: &Path, tags: &Tags) -> Track {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    // Version 2 names files "Artist - Title"; read that back when there are no tags.
    let (named_artist, named_title) = stem.split_once(" - ").unwrap_or(("", stem));
    let artist = tags.artist.as_deref().unwrap_or(named_artist);
    let id = tags
        .comment
        .as_deref()
        .and_then(|c| c.strip_prefix(ADDRESS));
    Track {
        video_id: id.map_or_else(|| id_of(path), str::to_owned),
        title: tags
            .title
            .clone()
            .unwrap_or_else(|| named_title.trim().to_owned()),
        artists: artist
            .split(", ")
            .filter(|name| !name.trim().is_empty())
            .map(|name| Named {
                name: name.trim().to_owned(),
                id: None,
            })
            .collect(),
        album: tags.album.clone().map(|name| Named { name, id: None }),
        duration_sec: (tags.seconds > 0.0).then_some(tags.seconds),
        thumbnail: tags.has_cover.then(|| format!("cover:{}", path.display())),
        index: tags.number,
        ..Track::default()
    }
}

/// Where a song's file is, if it is on this computer.
pub fn place(id: &str) -> Option<PathBuf> {
    if let Some(path) = id.strip_prefix(FILE) {
        return Some(PathBuf::from(path));
    }
    let known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    known.get(id).filter(|path| path.is_file()).cloned()
}

/// The YouTube songs that are downloaded, replacing what was known before.
pub fn know(files: impl IntoIterator<Item = (String, PathBuf)>) {
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    *known = files.into_iter().collect();
}

/// One more download, or one that moved.
pub fn add(id: String, path: PathBuf) {
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    known.insert(id, path);
}

/// A download that is gone.
pub fn forget(id: &str) {
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    known.remove(id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_its_own_place_and_a_download_is_found_by_id() {
        let path = std::env::temp_dir().join("ciel-local-test.flac");
        assert_eq!(place(&id_of(&path)), Some(path.clone()));
        std::fs::write(&path, b"x").unwrap();
        know([("abc".to_owned(), path.clone())]);
        assert_eq!(place("abc"), Some(path.clone()));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(place("abc"), None);
    }
}
