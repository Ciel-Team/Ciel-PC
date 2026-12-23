//! Saved songs are kept in `Music/Ciel/songs/Artist/Album`, with each song's lyrics
//! beside it and the album's moving cover as `cover.mp4`. A song without an album goes in
//! `Artist`. File names are cleaned as version 2 did. Songs saved by version 2 in its
//! flat layout still count.

mod flac;
pub(crate) mod mp4;

use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

use anyhow::{Context, Result, bail, ensure};
pub use mp4::Tagging;

/// The song with its tags written into it: FLAC or MP4, by what it is.
pub fn tag(bytes: &[u8], tags: &Tagging) -> Vec<u8> {
    match bytes.starts_with(b"fLaC") {
        true => flac::tag(bytes, tags),
        false => mp4::tag(bytes, tags),
    }
}

use crate::store::Library;

pub const SONG_KINDS: [&str; 12] = [
    "flac", "m4a", "mp3", "opus", "ogg", "webm", "wav", "aac", "alac", "mp4", "aiff", "aif",
];
const LYRIC_KINDS: [&str; 2] = ["ttml", "lrc"];
const ART_KINDS: [&str; 5] = ["mp4", "m4v", "mov", "webm", "ts"];
const COVER: &str = "cover";
const MOST_SONG: usize = 1 << 30;
const MOST_LYRICS: usize = 8 << 20;
const MOST_ART: usize = 128 << 20;

/// "AC/DC: Back in Black?" becomes "AC-DC- Back in Black-", without what Windows refuses.
pub fn clean_name(name: &str) -> String {
    let mut cleaned = String::new();
    let mut in_bad = false;
    for c in name.chars() {
        let bad = c < ' ' || "<>:\"/\\|?*".contains(c);
        if bad && !in_bad {
            cleaned.push('-');
        } else if !bad {
            cleaned.push(c);
        }
        in_bad = bad;
    }
    let cleaned = cleaned.trim_end_matches(['.', ' ']).trim();
    let cleaned: String = cleaned.chars().take(150).collect();
    let device = cleaned
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_lowercase();
    let reserved = ["con", "prn", "aux", "nul", "conin$", "conout$"];
    let numbered = ["com", "lpt"].iter().any(|start| {
        device.strip_prefix(start).is_some_and(|rest| {
            rest.chars().count() == 1
                && rest
                    .chars()
                    .all(|c| c.is_ascii_digit() || "¹²³".contains(c))
        })
    });
    if cleaned.is_empty() || reserved.contains(&device.as_str()) || numbered {
        "Track".into()
    } else {
        cleaned
    }
}

fn kind_of(path: &Path) -> String {
    let kind = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default();
    kind.to_lowercase()
}

fn stem_of(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_owned()
}

/// Letters and digits only, as version 2 reads an extension it's given.
fn clean_kind(kind: &str) -> String {
    let kind = kind.to_lowercase();
    kind.chars().filter(char::is_ascii_alphanumeric).collect()
}

/// Lower case, spaces squeezed: how version 2 compares names.
pub fn same(a: &str, b: &str) -> bool {
    let squeeze = |s: &str| {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    squeeze(a) == squeeze(b)
}

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub path: PathBuf,
    pub bytes: u64,
    pub changed: SystemTime,
    /// `ttml` or `lrc`, when lyrics were saved beside it.
    pub lyrics: Option<&'static str>,
}

impl File {
    pub fn stem(&self) -> String {
        stem_of(&self.path)
    }
}

#[derive(Clone, Debug)]
pub struct Downloads {
    pub songs: PathBuf,
    pub lyrics: PathBuf,
    pub thumbnails: PathBuf,
}

impl Downloads {
    pub fn new(library: &Library) -> Self {
        Self::at(&library.root)
    }

    pub fn at(root: &Path) -> Self {
        Self {
            songs: root.join("songs"),
            lyrics: root.join("lyrics"),
            thumbnails: root.join("thumbnails"),
        }
    }

    /// Where an album's songs go: `songs/Artist/Album`, `songs/Artist` for a song on no album.
    pub fn folder_for(&self, artist: &str, album: Option<&str>) -> PathBuf {
        let parts = [Some(artist), album].into_iter().flatten().map(str::trim);
        let mut folder = self.songs.clone();
        folder.extend(parts.filter(|part| !part.is_empty()).map(clean_name));
        folder
    }

    /// Writes a new file in its album's folder, numbered "(2)" and on when the name is taken
    /// there by any kind of song.
    pub fn save_song(
        &self,
        artist: &str,
        album: Option<&str>,
        title: &str,
        kind: &str,
        bytes: &[u8],
    ) -> Result<PathBuf> {
        let kind = clean_kind(kind);
        if !SONG_KINDS.contains(&kind.as_str()) || bytes.is_empty() || bytes.len() > MOST_SONG {
            bail!("Ciel doesn’t save this kind of file");
        }
        let folder = self.folder_for(artist, album);
        fs::create_dir_all(&folder)?;
        let taken: Vec<String> = fs::read_dir(&folder)?
            .filter_map(|entry| entry.ok())
            .map(|entry| stem_of(&entry.path()).to_lowercase())
            .collect();
        let base = clean_name(title);
        for n in 1.. {
            let stem = if n == 1 {
                base.clone()
            } else {
                format!("{base} ({n})")
            };
            if taken.contains(&stem.to_lowercase()) {
                continue;
            }
            let path = folder.join(format!("{stem}.{kind}"));
            match write_new(&path, bytes) {
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                done => return done.map(|()| path).context("could not save the song"),
            }
        }
        unreachable!("the numbers go on")
    }

    /// Lyrics go beside their song, named after it, and replace older ones.
    pub fn save_lyrics(&self, song: &Path, kind: &str, text: &str) -> Result<PathBuf> {
        let kind = clean_kind(kind);
        if !LYRIC_KINDS.contains(&kind.as_str())
            || text.trim().is_empty()
            || text.len() > MOST_LYRICS
        {
            bail!("these lyrics can’t be saved");
        }
        ensure!(self.holds(song), "lyrics only go beside a saved song");
        let path = song.with_extension(kind);
        fs::write(&path, text)?;
        Ok(path)
    }

    /// An album's moving cover, `cover.mp4` in its folder; a new one replaces the old.
    pub fn save_art(&self, artist: &str, album: &str, kind: &str, bytes: &[u8]) -> Result<PathBuf> {
        let kind = clean_kind(kind);
        if !ART_KINDS.contains(&kind.as_str()) || bytes.is_empty() || bytes.len() > MOST_ART {
            bail!("this moving cover can’t be saved");
        }
        let folder = self.folder_for(artist, Some(album));
        fs::create_dir_all(&folder)?;
        let path = folder.join(format!("{COVER}.{kind}"));
        fs::write(&path, bytes).context("could not save the moving cover")?;
        Ok(path)
    }
    /// Every saved song, in every folder, newest first.
    pub fn list(&self) -> Vec<File> {
        let mut files: Vec<File> = songs_in(&self.songs)
            .into_iter()
            .filter_map(|path| {
                let info = fs::metadata(&path).ok()?;
                Some(File {
                    bytes: info.len(),
                    changed: info.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                    lyrics: self.lyrics_of(&path).map(|(kind, _)| kind),
                    path,
                })
            })
            .collect();
        files.sort_by_key(|file| std::cmp::Reverse(file.changed));
        files
    }

    /// A song's lyrics file: beside it, else where version 2 kept them.
    fn lyrics_of(&self, song: &Path) -> Option<(&'static str, PathBuf)> {
        let stem = stem_of(song);
        let places = |kind: &'static str| {
            let old = self.lyrics.join(format!("{stem}.{kind}"));
            [song.with_extension(kind), old].map(|path| (kind, path))
        };
        LYRIC_KINDS
            .into_iter()
            .flat_map(places)
            .find(|(_, path)| path.is_file())
    }

    /// The lyrics saved beside a song: their kind and text.
    pub fn lyrics_for(&self, song: &Path) -> Option<(&'static str, String)> {
        if !self.holds(song) {
            return None;
        }
        let (kind, path) = self.lyrics_of(song)?;
        let text = fs::read_to_string(path).ok()?;
        (!text.trim().is_empty()).then_some((kind, text))
    }
    /// A song's moving cover: `cover.mp4` beside it or in its album's folder, else where version 2
    /// kept them, by the song's own name, then "Artist - Album", then the album.
    /// shortcut: Version 2 also reads the tags inside each clip; names cover what both apps save.
    pub fn art_for(&self, song: Option<&Path>, album: &str, artist: &str) -> Option<PathBuf> {
        let beside = song.and_then(Path::parent).map(Path::to_path_buf);
        let album_folder = (!album.trim().is_empty()).then(|| self.folder_for(artist, Some(album)));
        let cover = beside.into_iter().chain(album_folder).find_map(|folder| {
            ART_KINDS
                .into_iter()
                .map(|kind| folder.join(format!("{COVER}.{kind}")))
                .find(|path| path.is_file())
        });
        if cover.is_some() {
            return cover;
        }
        let clips: Vec<PathBuf> = fs::read_dir(&self.thumbnails)
            .ok()?
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|path| ART_KINDS.contains(&kind_of(path).as_str()))
            .collect();
        let named = |name: &str| {
            clips
                .iter()
                .find(|clip| same(&stem_of(clip), name))
                .cloned()
        };
        let by_song = song.and_then(|song| named(&stem_of(song)));
        let album = album.trim();
        by_song.or_else(|| {
            if album.is_empty() {
                return None;
            }
            let full = (!artist.is_empty()).then(|| clean_name(&format!("{artist} - {album}")));
            full.and_then(|full| named(&full))
                .or_else(|| named(&clean_name(album)))
        })
    }

    /// Whether a path is a song inside the songs folder that is still there.
    pub fn holds(&self, path: &Path) -> bool {
        inside(&self.songs, path) && is_song(path) && path.is_file()
    }

    /// Deletes a song, its lyrics unless another file shares its name, and its album's
    /// moving cover once no other song in `left` (album and artist) is from that album.
    pub fn remove(
        &self,
        path: &Path,
        album: &str,
        artist: &str,
        left: &[(String, String)],
    ) -> Result<()> {
        if !self.holds(path) {
            bail!("this isn’t a saved song");
        }
        let art = self.art_for(Some(path), album, artist);
        fs::remove_file(path)?;
        let stem = stem_of(path);
        let shared = self.list().iter().any(|file| same(&file.stem(), &stem));
        if !shared {
            for kind in LYRIC_KINDS {
                let _ = fs::remove_file(path.with_extension(kind));
                let _ = fs::remove_file(self.lyrics.join(format!("{stem}.{kind}")));
            }
        }
        let album_used = !album.trim().is_empty()
            && left.iter().any(|(other, by)| {
                same(other, album) && (artist.is_empty() || by.is_empty() || same(by, artist))
            });
        if let Some(art) = art
            && !(shared && same(&stem_of(&art), &stem))
            && !album_used
        {
            let _ = fs::remove_file(art);
        }
        // Remove the album and artist folders once they are empty.
        for folder in path.ancestors().skip(1) {
            if !folder.starts_with(&self.songs) || folder == self.songs {
                break;
            }
            if fs::remove_dir(folder).is_err() {
                break;
            }
        }
        Ok(())
    }
}

fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    if written.is_err() {
        let _ = fs::remove_file(path);
    }
    written
}

/// Whether `path` is inside `folder`, on the same drive, with no way out by "..".
pub fn inside(folder: &Path, path: &Path) -> bool {
    match (folder.canonicalize(), path.canonicalize()) {
        (Ok(folder), Ok(path)) => path.starts_with(&folder) && path != folder,
        _ => false,
    }
}

fn is_song(path: &Path) -> bool {
    let kind = kind_of(path);
    let cover = stem_of(path).eq_ignore_ascii_case(COVER) && ART_KINDS.contains(&kind.as_str());
    SONG_KINDS.contains(&kind.as_str()) && !cover
}

/// Every song in a folder and the folders inside it, for Local Music.
pub fn songs_in(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut waiting = vec![folder.to_path_buf()];
    while let Some(folder) = waiting.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            match entry.file_type() {
                // Do not follow links: they could loop forever.
                Ok(kind) if kind.is_dir() => waiting.push(path),
                Ok(kind) if kind.is_file() && is_song(&path) => {
                    found.push(path);
                }
                _ => {}
            }
        }
    }
    found.sort();
    found
}

#[cfg(test)]
mod tests;
