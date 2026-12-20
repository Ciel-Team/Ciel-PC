//! Saved songs: `Music/Ciel/songs`, their lyrics in `lyrics` and moving covers in
//! `thumbnails`, named and checked as 2.x does, so both apps share the folders.

mod mp4;

use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

use anyhow::{Context, Result, bail};
pub use mp4::{Tagging, tag};

use crate::store::Library;

pub const SONG_KINDS: [&str; 12] = [
    "flac", "m4a", "mp3", "opus", "ogg", "webm", "wav", "aac", "alac", "mp4", "aiff", "aif",
];
const LYRIC_KINDS: [&str; 2] = ["ttml", "lrc"];
const ART_KINDS: [&str; 5] = ["mp4", "m4v", "mov", "webm", "ts"];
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

/// Letters and digits only, as 2.x reads an extension it's given.
fn clean_kind(kind: &str) -> String {
    let kind = kind.to_lowercase();
    kind.chars().filter(char::is_ascii_alphanumeric).collect()
}

/// Lower case, spaces squeezed: how 2.x compares names.
pub fn same(a: &str, b: &str) -> bool {
    let squeeze = |s: &str| {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    squeeze(a) == squeeze(b)
}

/// A song on disk.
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

    /// Writes a new file, numbered "(2)" and on when the name is taken by any kind of song.
    pub fn save_song(&self, name: &str, kind: &str, bytes: &[u8]) -> Result<PathBuf> {
        let kind = clean_kind(kind);
        if !SONG_KINDS.contains(&kind.as_str()) || bytes.is_empty() || bytes.len() > MOST_SONG {
            bail!("Ciel doesn’t save this kind of file");
        }
        fs::create_dir_all(&self.songs)?;
        let taken: Vec<String> = fs::read_dir(&self.songs)?
            .filter_map(|entry| entry.ok())
            .map(|entry| stem_of(&entry.path()).to_lowercase())
            .collect();
        let base = clean_name(name);
        for n in 1.. {
            let stem = if n == 1 {
                base.clone()
            } else {
                format!("{base} ({n})")
            };
            if taken.contains(&stem.to_lowercase()) {
                continue;
            }
            let path = self.songs.join(format!("{stem}.{kind}"));
            match write_new(&path, bytes) {
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                done => return done.map(|()| path).context("could not save the song"),
            }
        }
        unreachable!("the numbers go on")
    }

    /// Lyrics are named after the song's file, and replace older ones.
    pub fn save_lyrics(&self, stem: &str, kind: &str, text: &str) -> Result<PathBuf> {
        let kind = clean_kind(kind);
        if !LYRIC_KINDS.contains(&kind.as_str())
            || text.trim().is_empty()
            || text.len() > MOST_LYRICS
        {
            bail!("these lyrics can’t be saved");
        }
        fs::create_dir_all(&self.lyrics)?;
        let path = self.lyrics.join(format!("{}.{kind}", clean_name(stem)));
        fs::write(&path, text)?;
        Ok(path)
    }

    /// A moving cover; the same file saved twice is kept once.
    pub fn save_art(&self, name: &str, kind: &str, bytes: &[u8]) -> Result<PathBuf> {
        let kind = clean_kind(kind);
        if !ART_KINDS.contains(&kind.as_str()) || bytes.is_empty() || bytes.len() > MOST_ART {
            bail!("this moving cover can’t be saved");
        }
        fs::create_dir_all(&self.thumbnails)?;
        let base = clean_name(name);
        for n in 1.. {
            let stem = if n == 1 {
                base.clone()
            } else {
                format!("{base} ({n})")
            };
            let path = self.thumbnails.join(format!("{stem}.{kind}"));
            match write_new(&path, bytes) {
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                    if fs::read(&path).is_ok_and(|old| old == bytes) {
                        return Ok(path);
                    }
                }
                done => {
                    return done
                        .map(|()| path)
                        .context("could not save the moving cover");
                }
            }
        }
        unreachable!("the numbers go on")
    }

    /// Every saved song, newest first.
    pub fn list(&self) -> Vec<File> {
        let Ok(entries) = fs::read_dir(&self.songs) else {
            return Vec::new();
        };
        let mut files: Vec<File> = entries
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_type().is_ok_and(|t| t.is_file()))
            .filter(|entry| SONG_KINDS.contains(&kind_of(&entry.path()).as_str()))
            .filter_map(|entry| {
                let info = entry.metadata().ok()?;
                let path = entry.path();
                let lyrics = self.lyrics_kind(&stem_of(&path));
                Some(File {
                    bytes: info.len(),
                    changed: info.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                    path,
                    lyrics,
                })
            })
            .collect();
        files.sort_by_key(|file| std::cmp::Reverse(file.changed));
        files
    }

    fn lyrics_kind(&self, stem: &str) -> Option<&'static str> {
        let has = |kind: &str| self.lyrics.join(format!("{stem}.{kind}")).is_file();
        LYRIC_KINDS.into_iter().find(|kind| has(kind))
    }

    /// The lyrics saved beside a song: their kind and text.
    pub fn lyrics_for(&self, song: &Path) -> Option<(&'static str, String)> {
        if !self.holds(song) {
            return None;
        }
        let stem = stem_of(song);
        LYRIC_KINDS.into_iter().find_map(|kind| {
            let text = fs::read_to_string(self.lyrics.join(format!("{stem}.{kind}"))).ok()?;
            (!text.trim().is_empty()).then_some((kind, text))
        })
    }

    /// A song's moving cover: by the song's own name, then "Artist - Album", then the album.
    /// shortcut: 2.x also reads the tags inside each clip; names cover what both apps save.
    pub fn art_for(&self, song: Option<&Path>, album: &str, artist: &str) -> Option<PathBuf> {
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
        inside(&self.songs, path) && SONG_KINDS.contains(&kind_of(path).as_str()) && path.is_file()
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
                // Links could lead round in circles, so they aren't followed.
                Ok(kind) if kind.is_dir() => waiting.push(path),
                Ok(kind) if kind.is_file() && SONG_KINDS.contains(&kind_of(&path).as_str()) => {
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
