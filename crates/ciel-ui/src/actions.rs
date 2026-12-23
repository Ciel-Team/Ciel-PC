//! What clicking a card or a row does.

use std::sync::{Mutex, PoisonError};

use ciel_core::{
    model::{Item, Kind, Track},
    player::{Source, SourceKind},
};
use ciel_runtime::Runtime;

use crate::nav::{Nav, Route};

pub fn source(title: &str, kind: SourceKind, id: Option<&str>) -> Source {
    Source {
        title: title.to_owned(),
        kind,
        id: id.map(str::to_owned),
    }
}

/// The page an item has, if it has one.
pub fn page_of(item: &Item) -> Option<Route> {
    match item.kind {
        Kind::Album => Some(Route::Album(item.id.clone())),
        Kind::Playlist if item.id.starts_with(ciel_core::spotify::MARK) => {
            Some(Route::SpotifyPlaylist(item.id.clone()))
        }
        Kind::Playlist | Kind::Podcast => Some(Route::Playlist(item.id.clone())),
        Kind::Artist => Some(Route::Artist(item.id.clone())),
        _ => None,
    }
}

/// A click on a card: a song plays, anything else opens.
pub fn open(runtime: &Runtime, nav: Nav, item: &Item) {
    if let Some(track) = item.track() {
        let from = source(&item.title, SourceKind::Other, None);
        runtime.play_one(track, from);
    } else if let Some(route) = page_of(item) {
        nav.go(route);
    }
}

/// The songs among some items, for a shelf that plays from any of them.
pub fn songs(items: &[Item]) -> Vec<Track> {
    items.iter().filter_map(Item::track).collect()
}

/// Keep the clipboard open: on Linux the copied text disappears when it closes.
fn clipboard<T>(
    with: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>,
) -> anyhow::Result<T> {
    static CLIPBOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);
    let mut kept = CLIPBOARD.lock().unwrap_or_else(PoisonError::into_inner);
    let board = match kept.as_mut() {
        Some(board) => board,
        None => kept.insert(arboard::Clipboard::new()?),
    };
    Ok(with(board)?)
}

/// Puts text on the clipboard.
pub fn copy_text(text: &str) {
    if let Err(problem) = clipboard(|board| board.set_text(text)) {
        eprintln!("clipboard: {problem:#}");
    }
}

/// Copies a picture (RGBA pixels) to the clipboard.
pub fn copy_image(width: u32, height: u32, rgba: Vec<u8>) -> anyhow::Result<()> {
    let picture = arboard::ImageData {
        width: width as usize,
        height: height as usize,
        bytes: rgba.into(),
    };
    clipboard(|board| board.set_image(picture))
}
