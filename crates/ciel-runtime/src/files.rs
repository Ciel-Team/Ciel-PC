//! Songs on this computer: saving them from YouTube, and reading the folders they are in.

use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use anyhow::{Context, Result, bail, ensure};
use ciel_core::{
    addons::{self, CopyFile, Found},
    canvas,
    downloads::{self, Downloads, Tagging},
    lyrics::lrc,
    matching::Recording,
    migration,
    model::Track,
    pictures::{self, Pictures},
};

use crate::{downloading::Going, motion::Covers, online::Online, player::local};

/// The settings version 2 keeps these under.
pub const DOWNLOADS: &str = "downloads";
pub const LOCAL_MUSIC: &str = "localMusic";
/// How wide the cover kept inside a download is.
const COVER: u32 = 1200;

/// A song on this computer.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub track: Track,
    pub path: PathBuf,
    pub bytes: u64,
    /// When the file was last written, which for a download is when it was saved.
    pub changed: SystemTime,
}

fn read(path: PathBuf) -> Saved {
    let info = std::fs::metadata(&path).ok();
    let tags = ciel_audio::tags(&path).unwrap_or_default();
    Saved {
        track: local::track_of(&path, &tags),
        bytes: info.as_ref().map_or(0, std::fs::Metadata::len),
        changed: info
            .and_then(|info| info.modified().ok())
            .unwrap_or(SystemTime::UNIX_EPOCH),
        path,
    }
}

/// Every download, newest first, and remembers where each is so that playing it reads
/// the file rather than streaming.
pub fn downloaded(downloads: &Downloads) -> Vec<Saved> {
    let found: Vec<Saved> = downloads.list().into_iter().map(|f| read(f.path)).collect();
    let online = found.iter().filter(|s| !local::is_file(&s.track.video_id));
    local::know(online.map(|s| (s.track.video_id.clone(), s.path.clone())));
    found
}

pub fn folders(online: &Online) -> Vec<PathBuf> {
    let saved = online.store().settings.get(LOCAL_MUSIC).cloned();
    let saved = saved.unwrap_or_default();
    let listed = saved["folders"].as_array().into_iter().flatten();
    listed
        .filter_map(|f| f.as_str())
        .map(PathBuf::from)
        .collect()
}

pub fn keep_folders(online: &Online, folders: &[PathBuf]) {
    let listed: Vec<String> = folders.iter().map(|f| f.display().to_string()).collect();
    online.keep(LOCAL_MUSIC, serde_json::json!({ "folders": listed }));
}

/// Where imported copies are kept, under the Ciel music folder.
const IMPORTED: &str = "Local Music";

/// Whether this is a copy Ciel made, its own to delete: imported here, or carried over
/// from Ciel 2.
pub fn is_import(root: &Path, song: &Path) -> bool {
    let own = [IMPORTED, migration::LOCAL_FOLDER];
    own.iter().any(|folder| song.starts_with(root.join(folder)))
}

/// Copies the chosen files into Local Music's own folder and lists it. The originals
/// are left as they are.
pub fn import(online: &Online, root: &Path, chosen: &[PathBuf]) -> Result<()> {
    let to = root.join(IMPORTED);
    fs::create_dir_all(&to)?;
    for source in chosen {
        let Some(target) = free_name(&to, source) else {
            continue;
        };
        fs::copy(source, target)?;
    }
    let mut listed = folders(online);
    if !listed.contains(&to) {
        listed.push(to);
        keep_folders(online, &listed);
    }
    Ok(())
}

/// A name for the copy that no other song has: none when this one is already there.
fn free_name(folder: &Path, source: &Path) -> Option<PathBuf> {
    let name = source.file_name()?;
    let size = |path: &Path| fs::metadata(path).map(|info| info.len()).ok();
    let stem = source.file_stem()?.to_string_lossy();
    let kind = source.extension().map(|kind| kind.to_string_lossy());
    let mut target = folder.join(name);
    let mut number = 1;
    while target.exists() {
        if size(&target) == size(source) {
            return None;
        }
        number += 1;
        target = folder.join(match &kind {
            Some(kind) => format!("{stem} ({number}).{kind}"),
            None => format!("{stem} ({number})"),
        });
    }
    Some(target)
}

/// The songs in the chosen folders.
pub fn local_music(folders: &[PathBuf]) -> Vec<Saved> {
    folders
        .iter()
        .flat_map(|folder| downloads::songs_in(folder))
        .map(read)
        .collect()
}

/// A whole file from an add-on's server.
fn whole(file: &CopyFile, going: &mut Going) -> Result<Vec<u8>> {
    const PART: u64 = 1 << 20;
    let mut all = Vec::new();
    while (all.len() as u64) < file.bytes {
        let from = all.len() as u64;
        if !going(from as f64 / file.bytes as f64) {
            bail!("stopped");
        }
        let part = file.read(from, (from + PART).min(file.bytes))?;
        ensure!(!part.is_empty(), "the file stopped arriving");
        all.extend(part);
    }
    Ok(all)
}

/// "flac" or "m4a": the kinds Ciel can write its tags into, and so know again.
fn kind_of(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"fLaC") {
        return Some("flac");
    }
    (bytes.get(4..8) == Some(b"ftyp")).then_some("m4a")
}

/// The song's sound and its kind of file: an add-on's copy when the chosen quality asks
/// add-ons and one has it, else YouTube's M4A.
fn sound(
    online: &Online,
    track: &Track,
    quality: &str,
    going: &mut Going,
) -> Result<(Vec<u8>, &'static str)> {
    let id = &track.video_id;
    if let Some((own, _)) = addons::parts(id) {
        let mut known = online.addons().into_iter();
        let addon = known.find(|addon| addon.id == own);
        let addon = addon.context("This song’s addon was removed")?;
        ensure!(
            online.servers.may_download(&addon),
            "{} does not allow downloads",
            addon.name()
        );
        let bytes = whole(&online.servers.open(&addon, id)?, going)?;
        let kind = kind_of(&bytes).context("this addon couldn’t download this track")?;
        return Ok((bytes, kind));
    }
    if matches!(quality, "auto" | "lossless")
        && let Some((mut addons, choices)) = online.takeover(id)
    {
        addons.retain(|addon| online.servers.may_download(addon));
        let slack = choices.length_slack_sec;
        let copy = online
            .servers
            .copy_of(&addons, &Recording::from(track), slack);
        let enough = |copy: &Found| quality != "lossless" || copy.format.lossless() == Some(true);
        if let Some(copy) = copy.filter(enough) {
            match whole(&copy.file, going) {
                Ok(bytes) => {
                    if let Some(kind) = kind_of(&bytes) {
                        return Ok((bytes, kind));
                    }
                }
                Err(problem) => eprintln!("download from {}: {problem:#}", copy.from),
            }
        }
    }
    let youtube = online.youtube()?;
    let stream = youtube.m4a(id, quality != "standard")?;
    Ok((youtube.read_all(&stream, going)?, "m4a"))
}

/// The song with what some lists leave out: its album, picture and artists.
fn filled(online: &Online, track: &Track) -> Track {
    let mut track = track.clone();
    let album = track.album.as_ref();
    let whole = album.is_some_and(|album| !album.name.is_empty())
        && track.thumbnail.is_some()
        && !track.artists.is_empty();
    if whole || addons::parts(&track.video_id).is_some() {
        return track;
    }
    let linked = online
        .youtube()
        .and_then(|youtube| youtube.links(&track.video_id));
    if let Ok(linked) = linked {
        if track.album.as_ref().is_none_or(|a| a.name.is_empty()) {
            track.album = linked.album;
        }
        if track.artists.is_empty() {
            track.artists = linked.artists;
        }
        track.thumbnail = track.thumbnail.or(linked.thumbnail);
        track.duration_sec = track.duration_sec.or(linked.duration_sec);
        track.index = track.index.or(linked.index);
    }
    track
}

/// A moving cover from an address of its own (Spotify's Canvas), for a download Apple had
/// none for. `address` is only asked when one is wanted.
pub fn keep_clip(
    online: &Online,
    downloads: &Downloads,
    track: &Track,
    song: &Path,
    address: impl FnOnce(&Track) -> Option<String>,
) {
    let wanted = online.store().settings.get(DOWNLOADS).cloned();
    if wanted.is_none_or(|wanted| wanted["downloadAnimatedArt"] != true) {
        return;
    }
    let track = filled(online, track);
    let Some(album) = track.album.as_ref().map(|album| album.name.as_str()) else {
        return;
    };
    let artist = track.artist_line();
    if album.is_empty() || downloads.art_for(Some(song), album, &artist).is_some() {
        return;
    }
    let Some(address) = address(&track) else {
        return;
    };
    let saved = canvas::at(&address)
        .and_then(|clip| downloads.save_art(&artist, album, "mp4", &clip).map(drop));
    if let Err(problem) = saved {
        eprintln!("download’s canvas: {problem:#}");
    }
}

/// Apple's moving cover, kept in the album's folder for offline playing.
fn keep_art(online: &Online, covers: &Covers, downloads: &Downloads, track: &Track, song: &Path) {
    let Some(album) = track.album.as_ref().map(|album| album.name.as_str()) else {
        return;
    };
    let artist = track.artist_line();
    if album.is_empty() || downloads.art_for(Some(song), album, &artist).is_some() {
        return;
    }
    let found = covers.song(online, track).and_then(|clip| match clip {
        Some(clip) => Ok(Some(clip)),
        None => covers.album(online, album, &artist),
    });
    let saved = found.and_then(|clip| match clip {
        Some(clip) => downloads.save_art(&artist, album, "mp4", &clip).map(drop),
        None => Ok(()),
    });
    if let Err(problem) = saved {
        eprintln!("download’s moving cover: {problem:#}");
    }
}

/// The sound, tagged, with its lyrics and moving cover beside it, as version 2 saves a song.
/// Takes as long as the download, which stops when `going` answers false.
pub fn save(
    online: &Online,
    covers: &Covers,
    downloads: &Downloads,
    track: &Track,
    going: &mut Going,
) -> Result<PathBuf> {
    let wanted = online.store().settings.get(DOWNLOADS).cloned();
    let wanted = wanted.unwrap_or_default();
    let quality = wanted["quality"].as_str().unwrap_or("auto");
    let (sound, kind) =
        sound(online, track, quality, going).context("the song couldn’t be downloaded")?;
    let track = &filled(online, track);
    let artist = track.artist_line();
    let album = track.album.as_ref().map(|a| a.name.clone());
    let album = album.filter(|a| !a.is_empty());
    let cover = track
        .thumbnail
        .as_deref()
        .and_then(|art| Pictures::default().load(&pictures::sized(art, COVER)).ok());
    let lyrics = (wanted["downloadLyrics"] != false)
        .then(|| online.lyrics(track))
        .flatten()
        .map(|found| lrc::write(&found.lines))
        .filter(|text| !text.trim().is_empty());
    let tags = Tagging {
        title: track.title.clone(),
        artist: artist.clone(),
        album: album.clone(),
        album_artist: (!artist.is_empty()).then(|| artist.clone()),
        number: track.index,
        lyrics: lyrics.clone(),
        cover,
        comment: Some(format!("{}{}", local::ADDRESS, track.video_id)),
    };
    let tagged = downloads::tag(&sound, &tags);
    let path = downloads.save_song(&artist, album.as_deref(), &track.title, kind, &tagged)?;
    if let Some(text) = &lyrics {
        let _ = downloads.save_lyrics(&path, "lrc", text);
    }
    local::add(track.video_id.clone(), path.clone());
    if wanted["downloadAnimatedArt"] == true {
        keep_art(online, covers, downloads, track, &path);
    }
    Ok(path)
}

/// Deletes downloads. The moving cover of an album stays while other songs use it.
pub fn delete(downloads: &Downloads, paths: &[PathBuf]) -> Result<()> {
    let mut all = downloaded(downloads);
    let named = |track: &Track| {
        let album = track.album.as_ref().map(|a| a.name.clone());
        (album.unwrap_or_default(), track.artist_line())
    };
    for path in paths {
        let at = all
            .iter()
            .position(|s| s.path == *path)
            .context("no such download")?;
        let song = all.remove(at);
        let left: Vec<(String, String)> = all.iter().map(|s| named(&s.track)).collect();
        let (album, artist) = named(&song.track);
        downloads.remove(path, &album, &artist, &left)?;
        local::forget(&song.track.video_id);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_import_never_writes_over_another_song() {
        let folder = std::env::temp_dir().join(format!("ciel-import-{}", std::process::id()));
        let from = folder.join("from");
        fs::create_dir_all(&from).unwrap();
        let song = from.join("a.mp3");
        fs::write(&song, "one").unwrap();
        assert_eq!(free_name(&folder, &song), Some(folder.join("a.mp3")));
        // The same song again is left alone.
        fs::write(folder.join("a.mp3"), "one").unwrap();
        assert_eq!(free_name(&folder, &song), None);
        // Another under the same name sits beside it.
        fs::write(&song, "another").unwrap();
        assert_eq!(free_name(&folder, &song), Some(folder.join("a (2).mp3")));
        assert!(is_import(&folder, &folder.join(IMPORTED).join("a.mp3")));
        assert!(!is_import(&folder, &song));
        fs::remove_dir_all(&folder).unwrap();
    }
}
