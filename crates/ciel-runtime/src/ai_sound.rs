//! Listens to a song for the marks an AI generator leaves.

use std::{fs::File, io};

use anyhow::Result;
use ciel_audio::{RATE, RemoteFile, decode_start, fakeprint};
use ciel_core::youtube::Download;

use crate::{online::Online, player::local};

/// Whether `id`, a YouTube song or a file, sounds made by AI. Only the start the model
/// looks at is fetched. None when the song is too short to tell.
pub fn sounds_ai(online: &Online, id: &str) -> Result<Option<bool>> {
    // shortcut: the five minutes are held in memory, about 190 MB at the most; score
    // them as they decode if that matters.
    let most = (fakeprint::SECONDS * RATE) as usize;
    let frames = match local::place(id) {
        Some(path) => decode_start(File::open(path)?, most)?,
        None => {
            let youtube = online.youtube()?;
            let mut download = Download::start(&youtube, id)?;
            let file = RemoteFile::new(download.stream.bytes, move |start, end| {
                download.read(start, end).map_err(io::Error::other)
            });
            decode_start(file, most)?
        }
    };
    let said = fakeprint::probability(&frames);
    Ok(said.map(|chance| chance >= fakeprint::THRESHOLD))
}
