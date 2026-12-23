//! Your library on this computer, as the phone's: signed out,
//! likes, saves and follows stay here and fill Library.

use ciel_core::model::{Item, Track};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::json;

use crate::online::Online;

const KEY: &str = "ownLibrary";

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
    }
}

pub(crate) fn keep(online: &Online, own: &Own) {
    online.store().settings.set(KEY, json!(own));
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
}
