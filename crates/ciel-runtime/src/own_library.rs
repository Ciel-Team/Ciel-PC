//! Your library on this computer, as the phone's: signed out,
//! likes, saves, follows and playlists stay here and fill Library.

use std::io::Cursor;

use anyhow::Result;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use ciel_core::{
    model::{Item, Kind, ListPage, Track},
    presence,
};
use image::{ImageFormat, imageops::FilterType};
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

/// A name, words and cover chosen for a playlist, over the ones it came with.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Look {
    /// The playlist's page.
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub about: Option<String>,
    /// A picture, as a `data:` address.
    #[serde(default)]
    pub cover: Option<String>,
}

impl Look {
    pub fn dress(&self, page: &mut ListPage) {
        if let Some(title) = &self.title {
            page.title.clone_from(title);
        }
        if self.about.is_some() {
            page.description.clone_from(&self.about);
        }
        if self.cover.is_some() {
            page.thumbnail.clone_from(&self.cover);
        }
    }

    pub fn dress_card(&self, card: &mut Item) {
        if let Some(title) = &self.title {
            card.title.clone_from(title);
        }
        if self.cover.is_some() {
            card.thumbnail.clone_from(&self.cover);
        }
    }
}

/// What was chosen for a playlist's page. Read for every card, so it parses only its own.
pub fn look(online: &Online, page: &str) -> Option<Look> {
    let store = online.store();
    let looks = store.settings.get(KEY)?["looks"].as_array()?;
    let one = looks.iter().find(|one| one["id"] == page)?;
    Look::deserialize(one).ok()
}

/// Keeps it in place of the one before. One with nothing chosen is forgotten.
pub fn set_look(online: &Online, look: Look) {
    let mut own = read(online);
    own.looks.retain(|kept| kept.id != look.id);
    if look.title.is_some() || look.about.is_some() || look.cover.is_some() {
        own.looks.push(look);
    }
    keep(online, &own);
}

/// A chosen picture, made square and small enough to keep with the library.
pub fn cover(picture: &[u8]) -> Result<String> {
    const SIDE: u32 = 544;
    let picture = image::load_from_memory(picture)?;
    let picture = picture.resize_to_fill(SIDE, SIDE, FilterType::Lanczos3);
    let mut jpeg = Cursor::new(Vec::new());
    picture.to_rgb8().write_to(&mut jpeg, ImageFormat::Jpeg)?;
    let jpeg = STANDARD.encode(jpeg.into_inner());
    Ok(format!("data:image/jpeg;base64,{jpeg}"))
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
    #[serde(default)]
    pub looks: Vec<Look>,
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
        looks: list(&saved, "looks"),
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

pub fn rename(online: &Online, page: &str, title: &str) {
    change(online, page, |list| title.clone_into(&mut list.title));
}

pub fn delete(online: &Online, page: &str) {
    let mut own = read(online);
    own.playlists.retain(|list| list.page_id() != page);
    own.looks.retain(|look| look.id != page);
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
    fn a_chosen_picture_becomes_a_small_square_and_only_what_was_chosen_shows() {
        let mut png = Cursor::new(Vec::new());
        image::RgbImage::new(900, 600)
            .write_to(&mut png, ImageFormat::Png)
            .unwrap();
        let chosen = cover(png.get_ref()).unwrap();
        let jpeg = STANDARD.decode(chosen.split(',').nth(1).unwrap()).unwrap();
        let back = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((back.width(), back.height()), (544, 544));
        assert!(cover(b"not a picture").is_err());

        let mut card = Item {
            title: "Theirs".into(),
            ..Item::default()
        };
        let look = Look {
            cover: Some(chosen.clone()),
            ..Look::default()
        };
        look.dress_card(&mut card);
        assert_eq!(
            (card.title.as_str(), card.thumbnail),
            ("Theirs", Some(chosen))
        );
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
