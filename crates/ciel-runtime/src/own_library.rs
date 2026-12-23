//! Your library on this computer, as the phone's: signed out,
//! likes, saves, follows and playlists stay here and fill Library.

use ciel_core::{
    model::{Item, Kind, Track},
    presence,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::json;

use crate::{online::Online, year_by_year::Challenge};

const KEY: &str = "ownLibrary";
/// Marks the pages of playlists kept on this computer.
pub const PLAYLIST: &str = "local:playlist:";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct List {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub songs: Vec<Track>,
}

impl List {
    pub fn page_id(&self) -> String {
        format!("{PLAYLIST}{}", self.id)
    }

    /// As a card in the library.
    pub fn card(&self) -> Item {
        Item {
            kind: Kind::Playlist,
            id: self.page_id(),
            title: self.title.clone(),
            subtitle: format!("Songs: {}", self.songs.len()),
            thumbnail: self.songs.first().and_then(|song| song.thumbnail.clone()),
            ..Item::default()
        }
    }

    /// Adds the songs it does not hold yet. Gives how many.
    pub(crate) fn fill(&mut self, songs: impl IntoIterator<Item = Track>) -> usize {
        let before = self.songs.len();
        for song in songs {
            if !self.songs.iter().any(|held| held.video_id == song.video_id) {
                self.songs.push(song);
            }
        }
        self.songs.len() - before
    }
}

/// Everything kept, newest first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Own {
    #[serde(default)]
    pub liked: Vec<Track>,
    /// Albums and playlists.
    #[serde(default)]
    pub saved: Vec<Item>,
    /// Artists.
    #[serde(default)]
    pub followed: Vec<Item>,
    #[serde(default)]
    pub playlists: Vec<List>,
    /// Year by Year games.
    #[serde(default)]
    pub challenges: Vec<Challenge>,
}

/// One list, without whatever in it can't be read.
fn list<T: DeserializeOwned>(all: &serde_json::Value, name: &str) -> Vec<T> {
    let listed = all[name].as_array().into_iter().flatten();
    listed.filter_map(|one| T::deserialize(one).ok()).collect()
}

pub fn read(online: &Online) -> Own {
    let saved = online.store().settings.get(KEY).cloned();
    let saved = saved.unwrap_or_default();
    Own {
        liked: list(&saved, "liked"),
        saved: list(&saved, "saved"),
        followed: list(&saved, "followed"),
        playlists: list(&saved, "playlists"),
        challenges: list(&saved, "challenges"),
    }
}

pub(crate) fn keep(online: &Online, own: &Own) {
    online.keep(KEY, json!(own));
}

/// Puts it first, or takes it away if it is there already.
fn toggle<T>(list: &mut Vec<T>, one: T, same: impl Fn(&T, &T) -> bool) {
    let before = list.len();
    list.retain(|kept| !same(kept, &one));
    if list.len() == before {
        list.insert(0, one);
    }
}

pub fn toggle_liked(online: &Online, track: Track) {
    let mut own = read(online);
    toggle(&mut own.liked, track, |a, b| a.video_id == b.video_id);
    keep(online, &own);
}

pub fn toggle_saved(online: &Online, item: Item) {
    let mut own = read(online);
    toggle(&mut own.saved, item, |a, b| a.id == b.id);
    keep(online, &own);
}

pub fn set_followed(online: &Online, artist: Item, followed: bool) {
    let mut own = read(online);
    own.followed.retain(|kept| kept.id != artist.id);
    if followed {
        own.followed.insert(0, artist);
    }
    keep(online, &own);
}

/// The playlist behind a page.
pub fn playlist(online: &Online, page: &str) -> Option<List> {
    let lists = read(online).playlists;
    lists.into_iter().find(|list| list.page_id() == page)
}

/// Makes a playlist and gives its page.
pub fn new_playlist(online: &Online, title: &str, songs: Vec<Track>) -> String {
    let mut own = read(online);
    let mut list = List {
        id: presence::new_id(),
        title: title.to_owned(),
        songs: Vec::new(),
    };
    list.fill(songs);
    let page = list.page_id();
    own.playlists.insert(0, list);
    keep(online, &own);
    page
}

fn change(online: &Online, page: &str, how: impl FnOnce(&mut List)) {
    let mut own = read(online);
    if let Some(list) = own.playlists.iter_mut().find(|list| list.page_id() == page) {
        how(list);
        keep(online, &own);
    }
}

pub fn add_to(online: &Online, page: &str, songs: Vec<Track>) {
    change(online, page, |list| {
        list.fill(songs);
    });
}

pub fn set_songs(online: &Online, page: &str, songs: Vec<Track>) {
    change(online, page, |list| list.songs = songs);
}

pub fn unlist(online: &Online, page: &str, video_id: &str) {
    change(online, page, |list| {
        list.songs.retain(|song| song.video_id != video_id);
    });
}

pub fn delete(online: &Online, page: &str) {
    let mut own = read(online);
    own.playlists.retain(|list| list.page_id() != page);
    keep(online, &own);
}

/// Likes these, leaving what is liked already.
pub fn like_all(online: &Online, songs: Vec<Track>) {
    let mut own = read(online);
    let mut liked = List {
        songs: std::mem::take(&mut own.liked),
        ..List::default()
    };
    liked.fill(songs);
    own.liked = liked.songs;
    keep(online, &own);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_toggle_takes_it_away() {
        let mut list = vec![1, 2];
        toggle(&mut list, 3, |a, b| a == b);
        assert_eq!(list, [3, 1, 2]);
        toggle(&mut list, 1, |a, b| a == b);
        assert_eq!(list, [3, 2]);
    }

    #[test]
    fn a_playlist_holds_each_song_once() {
        let song = |id: &str| Track {
            video_id: id.into(),
            ..Track::default()
        };
        let mut list = List::default();
        assert_eq!(list.fill([song("a"), song("b"), song("a")]), 2);
        assert_eq!(list.fill([song("b")]), 0);
        assert_eq!(list.card().subtitle, "Songs: 2");
    }
}
