//! Downloads and Local Music: songs on this computer, saved and named as 2.x does.

mod download;
mod folders;

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
};

use anyhow::{Context, Result};
use ciel_audio::Tags;
use ciel_core::{
    apple::Quality,
    downloads::{self, Downloads, Tagging, songs_in},
    lyrics::{Finder, Query, lrc},
    model::{Named, Track},
    pictures::{Pictures, sized},
};
use serde_json::{Value, json};
use slint::ComponentHandle;

use super::{Screen, browse::Browse, list, tell};
use crate::{App, Pages, Saved as View, Toast, player::local};
use download::download;
use folders::{add_folder, keep_folders, save, show_folders};

const SETTINGS: &str = "downloads";
const LOCAL: &str = "localMusic";
/// Written into each download, so Ciel knows the song again.
const ADDRESS: &str = "https://music.youtube.com/watch?v=";
const COVER: u32 = 1200;

/// A song file and what its tags say.
#[derive(Clone)]
struct Entry {
    path: PathBuf,
    tags: Tags,
    track: Track,
}

#[derive(Default)]
struct Inner {
    downloads: Option<Downloads>,
    entries: Vec<Entry>,
    saving: HashSet<String>,
    folders: Vec<PathBuf>,
    /// The page Downloads were last shown on, to show them again when they change.
    shown: Option<Browse>,
}

/// Shared by every screen that saves or shows songs on this computer.
#[derive(Clone, Default)]
pub(super) struct Shelf(Arc<Mutex<Inner>>);

impl Shelf {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The song a file holds: YouTube's, when Ciel saved it, so likes and radio still work.
fn track_of(path: &Path, tags: &Tags) -> Track {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    // 2.x names files "Artist - Title" and reads them back that way when tags say nothing.
    let (named_artist, named_title) = stem.split_once(" - ").unwrap_or(("", stem));
    let artist = tags.artist.as_deref().unwrap_or(named_artist);
    let id = tags
        .comment
        .as_deref()
        .and_then(|c| c.strip_prefix(ADDRESS));
    Track {
        video_id: id.map_or_else(|| local::id_of(path), str::to_owned),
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

fn read(path: &Path) -> Entry {
    let tags = ciel_audio::tags(path).unwrap_or_default();
    Entry {
        track: track_of(path, &tags),
        path: path.to_path_buf(),
        tags,
    }
}

pub(super) fn join(app: &App, screen: &Screen, downloads: Downloads) {
    let store = screen.online.store();
    let saved = store.settings.get(SETTINGS).cloned().unwrap_or_default();
    let folders = store.settings.get(LOCAL).cloned().unwrap_or_default();

    drop(store);
    let view = app.global::<View>();
    view.set_lyrics(saved["downloadLyrics"].as_bool().unwrap_or(true));
    view.set_art(saved["downloadAnimatedArt"].as_bool().unwrap_or(false));
    let folders: Vec<PathBuf> = folders["folders"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(PathBuf::from)
        .collect();
    show_folders(app, &folders);
    {
        let mut inner = screen.saved.lock();
        inner.downloads = Some(downloads);
        inner.folders = folders;
    }
    rescan(screen);

    let on = screen.clone();
    view.on_look(move |id| look(&on, id.as_str()));
    let on = screen.clone();
    view.on_download(move |id: slint::SharedString| {
        if let Some(track) = on.songs.get(&id) {
            download(&on, vec![track]);
        }
    });
    let on = screen.clone();
    view.on_remove(move |id: slint::SharedString| {
        let done = remove(&on, &id);
        let app = on.window.unwrap();
        if done.is_ok() {
            app.global::<Toast>().invoke_say("Removed download".into());
        }
        tell(&app, done);
        rescan(&on);
    });
    view.on_reveal(|id| reveal(local::place(id.as_str()).as_deref()));
    let on = screen.clone();
    view.on_open_folder(move || {
        let folder = on.saved.lock().downloads.as_ref().map(|d| d.songs.clone());
        reveal(folder.as_deref());
    });
    let on = screen.clone();
    view.on_save(move || save(&on));
    let on = screen.clone();
    view.on_add_folder(move || add_folder(&on));
    let on = screen.clone();
    view.on_remove_folder(move |at| {
        let mut inner = on.saved.lock();
        if (at as usize) < inner.folders.len() {
            inner.folders.remove(at as usize);
        }
        let folders = inner.folders.clone();
        drop(inner);
        keep_folders(&on, &folders);
    });
}

fn look(screen: &Screen, id: &str) {
    let inner = screen.saved.lock();
    let state = if local::is_file(id) {
        let downloaded = inner.entries.iter().any(|e| e.track.video_id == id);
        if downloaded { "saved" } else { "file" }
    } else if inner.saving.contains(id) {
        "saving"
    } else if local::place(id).is_some() {
        "saved"
    } else {
        ""
    };
    drop(inner);
    screen
        .window
        .unwrap()
        .global::<View>()
        .set_state(state.into());
}

/// Reads the downloads folder again, away from the window.
fn rescan(screen: &Screen) {
    let screen = screen.clone();
    thread::spawn(move || {
        let downloads = screen.saved.lock().downloads.clone();
        let files = downloads.map(|d| d.list()).unwrap_or_default();
        let entries: Vec<Entry> = files.iter().map(|file| read(&file.path)).collect();
        let online = entries
            .iter()
            .filter(|e| !local::is_file(&e.track.video_id));
        local::know(online.map(|e| (e.track.video_id.clone(), e.path.clone())));
        screen.songs.know(entries.iter().map(|e| e.track.clone()));
        screen.saved.lock().entries = entries;
        let _ = screen.window.upgrade_in_event_loop(move |app| {
            let shown = screen.saved.lock().shown.clone();
            let page = app.global::<Pages>().get_page();
            if let Some(browse) = shown.filter(|_| page == "/library/downloads") {
                show(&browse, &page);
            }
        });
    });
}

/// The Library's Downloads and Local Music pages.
pub(super) fn show(browse: &Browse, page: &str) -> bool {
    let local = match page {
        "/library/downloads" => false,
        "/library/local" => true,
        _ => return false,
    };
    let screen = browse.screen.clone();
    screen.saved.lock().shown = Some(browse.clone());
    let browse = browse.clone();
    let app = screen.window.unwrap();
    let view = app.global::<crate::Browse>();
    view.set_title(if local { "Local Music" } else { "Downloads" }.into());
    view.set_loading(true);
    view.set_problem("".into());
    view.set_has_more(false);
    view.set_shelves(list([]));
    view.set_grid(list([]));
    view.set_categories(list([]));
    thread::spawn(move || {
        let tracks: Vec<Track> = if local {
            let folders = screen.saved.lock().folders.clone();
            let files = folders.iter().flat_map(|folder| songs_in(folder));
            files.map(|path| read(&path).track).collect()
        } else {
            screen
                .saved
                .lock()
                .entries
                .iter()
                .map(|e| e.track.clone())
                .collect()
        };
        let _ = screen.window.upgrade_in_event_loop(move |app| {
            let pages = app.global::<Pages>();
            if pages.get_page()
                != if local {
                    "/library/local"
                } else {
                    "/library/downloads"
                }
            {
                return;
            }
            let view = app.global::<crate::Browse>();
            view.set_loading(false);
            if tracks.is_empty() {
                let empty = match local {
                    true => "Add a folder of songs in Settings → Sound and Downloads.",
                    false => "Choose Download in a song’s menu to keep it on this computer.",
                };
                view.set_problem(empty.into());
            }
            browse.show_tracks(
                &view,
                if local { "Local Music" } else { "Downloads" },
                tracks,
            );
        });
    });
    true
}

fn remove(screen: &Screen, id: &str) -> Result<()> {
    let inner = screen.saved.lock();
    let downloads = inner
        .downloads
        .clone()
        .context("there is no library folder")?;
    let entry = inner
        .entries
        .iter()
        .find(|e| e.track.video_id == id)
        .cloned();
    let entry = entry.context("this song isn’t downloaded")?;
    let left: Vec<(String, String)> = inner
        .entries
        .iter()
        .filter(|e| e.path != entry.path)
        .map(|e| {
            (
                e.tags.album.clone().unwrap_or_default(),
                e.tags.artist.clone().unwrap_or_default(),
            )
        })
        .collect();
    drop(inner);
    let album = entry.tags.album.clone().unwrap_or_default();
    let artist = entry.tags.artist.clone().unwrap_or_default();
    // The rescan after this forgets it; until then, a missing file is never played.
    downloads.remove(&entry.path, &album, &artist, &left)?;
    Ok(())
}

/// Shows a file, or opens a folder, in Windows' file manager.
fn reveal(path: Option<&Path>) {
    let Some(path) = path else { return };
    let mut explorer = Command::new("explorer");
    if path.is_file() {
        explorer.arg(format!("/select,{}", path.display()));
    } else {
        explorer.arg(path);
    }
    if let Err(problem) = explorer.spawn() {
        eprintln!("reveal: {problem}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_named_by_its_tags_or_else_by_its_name() {
        let path = Path::new(r"C:\Music\Ciel\songs\Daft Punk - One More Time.m4a");
        let bare = track_of(path, &Tags::default());
        assert_eq!(bare.title, "One More Time");
        assert_eq!(bare.artists[0].name, "Daft Punk");
        assert!(local::is_file(&bare.video_id));
        let tags = Tags {
            title: Some("Song".into()),
            artist: Some("A, B".into()),
            comment: Some(format!("{ADDRESS}abc123")),
            has_cover: true,
            ..Tags::default()
        };
        let tagged = track_of(path, &tags);
        assert_eq!(
            (tagged.video_id.as_str(), tagged.artists.len()),
            ("abc123", 2)
        );
        assert!(tagged.thumbnail.unwrap().starts_with("cover:"));
    }
}

/// Saves a real song as a download would, then reads it back as the Library does.
/// `cargo test -p ciel-app a_download -- --ignored --nocapture`
#[cfg(test)]
#[test]
#[ignore = "needs the internet"]
fn a_download_plays_and_says_what_it_is() {
    let id = "ZEcqHA7dbwM";
    let youtube = ciel_core::youtube::YouTube::connect().unwrap();
    let sound = match youtube.read_m4a(id) {
        Ok(sound) => sound,
        // The refused connections noted at `read_m4a`: not this test's to judge.
        Err(problem) => return println!("refused, try again: {problem}"),
    };
    let tags = Tagging {
        title: "Title".into(),
        artist: "One, Two".into(),
        album: Some("Album".into()),
        lyrics: Some("[00:01.00]La".into()),
        comment: Some(format!("{ADDRESS}{id}")),
        ..Tagging::default()
    };
    let folder = std::env::temp_dir().join("ciel-download-test");
    let _ = std::fs::remove_dir_all(&folder);
    let downloads = Downloads::at(&folder);
    let path = downloads
        .save_song("One, Two - Title", "m4a", &downloads::tag(&sound, &tags))
        .unwrap();
    let entry = read(&path);
    println!(
        "{} bytes, {:.1} s, {:?}",
        sound.len(),
        entry.tags.seconds,
        entry.tags
    );
    assert_eq!(
        (entry.track.video_id.as_str(), entry.track.title.as_str()),
        (id, "Title")
    );
    assert_eq!(
        (entry.track.artists.len(), entry.tags.album.as_deref()),
        (2, Some("Album"))
    );
    assert!(entry.tags.seconds > 30.0);
    let file = std::fs::File::open(&path).unwrap();
    assert!(ciel_audio::Song::open(file, 10.0).is_ok());
    std::fs::remove_dir_all(folder).unwrap();
}
