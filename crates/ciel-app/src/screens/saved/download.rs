//! Saving songs from YouTube, one after another, with their lyrics and moving cover.

use super::*;

/// Saves songs one after another, telling the window as each is done.
pub(super) fn download(screen: &Screen, tracks: Vec<Track>) {
    let mut inner = screen.saved.lock();
    let tracks: Vec<Track> = tracks
        .into_iter()
        .filter(|t| local::is_youtube(&t.video_id) && local::place(&t.video_id).is_none())
        .filter(|t| inner.saving.insert(t.video_id.clone()))
        .collect();
    let count = inner.saving.len();
    drop(inner);
    let app = screen.window.unwrap();
    app.global::<View>().set_saving(count as i32);
    match tracks.as_slice() {
        [] => {
            return app
                .global::<Toast>()
                .invoke_say("Already downloaded".into());
        }
        [one] => app
            .global::<Toast>()
            .invoke_say(format!("Downloading “{}”…", one.title).into()),
        many => app
            .global::<Toast>()
            .invoke_say(format!("Downloading {} songs…", many.len()).into()),
    }
    let settings = app.global::<View>();
    let (lyrics, art) = (settings.get_lyrics(), settings.get_art());
    let screen = screen.clone();
    thread::spawn(move || {
        for track in tracks {
            let done = save_one(&screen, &track, lyrics, art);
            let id = track.video_id.clone();
            let mut inner = screen.saved.lock();
            inner.saving.remove(&id);
            let left = inner.saving.len();
            drop(inner);
            let title = track.title.clone();
            let _ = screen.window.upgrade_in_event_loop(move |app| {
                app.global::<View>().set_saving(left as i32);
                match done {
                    Ok(()) => app
                        .global::<Toast>()
                        .invoke_say(format!("Downloaded “{title}”").into()),
                    Err(problem) => tell(
                        &app,
                        Err(problem.context(format!("Couldn’t download “{title}”"))),
                    ),
                }
            });
            rescan(&screen);
        }
    });
}

/// As 2.x: YouTube's M4A, tagged, then its lyrics and moving cover beside it.
fn save_one(screen: &Screen, track: &Track, want_lyrics: bool, want_art: bool) -> Result<()> {
    let downloads = screen
        .saved
        .lock()
        .downloads
        .clone()
        .context("there is no library folder")?;
    let youtube = screen.online.youtube()?;
    // shortcut: no quality to choose, since without add-ons every one is this M4A; ask once add-ons come.
    let sound = youtube.read_m4a(&track.video_id)?;
    let artist = track.artist_line();
    let album = track
        .album
        .as_ref()
        .map(|a| a.name.clone())
        .filter(|a| !a.is_empty());
    let cover = track
        .thumbnail
        .as_deref()
        .and_then(|art| Pictures::default().load(&sized(art, COVER)).ok());
    let found = want_lyrics.then(|| lyrics(screen, track)).flatten();
    let tags = Tagging {
        title: track.title.clone(),
        artist: artist.clone(),
        album: album.clone(),
        album_artist: (!artist.is_empty()).then(|| artist.clone()),
        number: track.index,
        lyrics: found.clone(),
        cover,
        comment: Some(format!("{ADDRESS}{}", track.video_id)),
    };
    let name = if artist.is_empty() {
        track.title.clone()
    } else {
        format!("{artist} - {}", track.title)
    };
    let path = downloads.save_song(&name, "m4a", &downloads::tag(&sound, &tags))?;
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if let Some(text) = &found {
        let _ = downloads.save_lyrics(stem, "lrc", text);
    }
    if want_art && let Some(album) = &album {
        let _ = save_art(screen, &downloads, album, &artist);
    }
    Ok(())
}

fn lyrics(screen: &Screen, track: &Track) -> Option<String> {
    let settings = crate::screens::lyrics::read_settings(&screen.online.store().settings);
    let youtube = screen.online.youtube().ok();
    let finder = Finder::default();
    let (sources, words) = (settings.enabled(), settings.prefer_syllables);
    let found = finder.find(
        youtube.as_ref(),
        Query::new(track),
        sources,
        words,
        Arc::new(|_, _| {}),
    )?;
    Some(lrc::write(&found.lines)).filter(|text| !text.trim().is_empty())
}

/// An album's moving cover, once for all its songs.
fn save_art(screen: &Screen, downloads: &Downloads, album: &str, artist: &str) -> Result<()> {
    if downloads.art_for(None, album, artist).is_some() {
        return Ok(());
    }
    let apple = screen.apple()?;
    let motion = apple
        .album_motion(album, artist)?
        .context("no moving cover")?;
    let clip = apple.clip(&motion, Quality::Auto)?;
    let tags = Tagging {
        title: album.to_owned(),
        artist: artist.to_owned(),
        album: Some(album.to_owned()),
        album_artist: (!artist.is_empty()).then(|| artist.to_owned()),
        ..Tagging::default()
    };
    let name = if artist.is_empty() {
        album.to_owned()
    } else {
        format!("{artist} - {album}")
    };
    downloads.save_art(&name, "mp4", &downloads::tag(&clip, &tags))?;
    Ok(())
}
