//! Songs on this computer: downloads and Local Music. Their ids are YouTube's when a
//! download knows it, and `file:` and the path otherwise.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{LazyLock, Mutex, PoisonError},
};

const FILE: &str = "file:";

static KNOWN: LazyLock<Mutex<HashMap<String, PathBuf>>> = LazyLock::new(Mutex::default);

pub fn id_of(path: &std::path::Path) -> String {
    format!("{FILE}{}", path.display())
}

pub fn is_file(id: &str) -> bool {
    id.starts_with(FILE)
}

/// Whether YouTube knows the song, so not a file, an add-on’s or Spotify’s.
pub fn is_youtube(id: &str) -> bool {
    let others = [FILE, ciel_core::addons::MARK, ciel_core::spotify::MARK];
    !others.iter().any(|mark| id.starts_with(mark))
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
