//! Real replies from YouTube Music must read exactly as Ciel 2.x reads them.
//! `expected` holds what 2.x's own code made of each one.

use std::{fmt::Debug, fs::File, path::PathBuf};

use ciel_core::{
    model::BrowsePage,
    youtube::{pages, panel},
};
use flate2::read::GzDecoder;
use serde::de::DeserializeOwned;
use serde_json::Value;

fn folder() -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests/fixtures/innertube"]
        .iter()
        .collect()
}

fn reply(name: &str) -> Value {
    let file = File::open(folder().join(format!("{name}.json.gz"))).unwrap();
    serde_json::from_reader(GzDecoder::new(file)).unwrap()
}

#[track_caller]
fn same<T: DeserializeOwned + PartialEq + Debug>(ours: T, name: &str) {
    same_but(ours, name, |_| {});
}

#[track_caller]
fn same_but<T: DeserializeOwned + PartialEq + Debug>(ours: T, name: &str, but: impl Fn(&mut T)) {
    let file = File::open(folder().join(format!("expected/{name}.json"))).unwrap();
    let mut theirs: T = serde_json::from_reader(file).unwrap();
    but(&mut theirs);
    if ours != theirs {
        let (ours, theirs) = (format!("{ours:#?}"), format!("{theirs:#?}"));
        let mut lines = ours.lines().zip(theirs.lines()).enumerate();
        let difference = lines.find(|(_, (a, b))| a != b);
        panic!("{name} differs (line, (ours, theirs)): {difference:?}");
    }
}

#[test]
fn home() {
    let reply = reply("browse-home");
    same(pages::shelves(&reply), "home");
    assert!(pages::next_shelves(&reply).is_some());
}

#[test]
fn explore() {
    same(pages::shelves(&reply("browse-explore")), "explore");
}

#[test]
fn categories() {
    let reply = reply("browse-moods-and-genres");
    same(pages::categories(&reply), "categories");
}

#[test]
fn album() {
    let ours = pages::album("MPREb_test", &reply("browse-album"));
    // 2.x takes the token of "Save to library" for the one that removes from history.
    for track in &ours.tracks {
        assert_eq!(track.history_token, None);
    }
    same_but(ours, "album", |theirs| {
        for track in &mut theirs.tracks {
            track.history_token = None;
        }
    });
}

#[test]
fn playlist() {
    let reply = reply("browse-playlist");
    same(pages::playlist("VLtest", &reply), "playlist");
}

#[test]
fn artist() {
    let mut ours = pages::artist("UCtest", &reply("browse-artist"));
    // 2.x’s reader looks for it where this reply no longer keeps it.
    let audience = ours.audience.take();
    assert_eq!(audience.as_deref(), Some("206M monthly audience"));
    same(ours, "artist");
}

#[test]
fn search() {
    same(pages::search(&reply("search-all")), "search");
}

#[test]
fn search_for_one_kind() {
    same(pages::found_tracks(&reply("search-songs")), "search-songs");
    same(pages::found_items(&reply("search-albums")), "search-albums");
}

#[test]
fn suggestions() {
    let reply = reply("search-suggestions");
    same(pages::suggestions(&reply), "suggestions");
}

#[test]
fn new_releases() {
    let ours = pages::browse(&reply("browse-new-releases"));
    // 2.x's reader leaves the title out and its screen fills it in.
    assert_eq!(ours.title, "New releases");
    let title = String::new();
    same(BrowsePage { title, ..ours }, "new-releases");
}

#[test]
fn radio() {
    let reply = reply("next-radio");
    same(panel::radio("QQnc-hM80UQ", &reply), "radio");
    let song = panel::watched("QQnc-hM80UQ", &reply).unwrap();
    assert!(song.artists.iter().all(|artist| artist.id.is_some()));
}

#[test]
fn nothing_breaks_on_an_empty_reply() {
    let empty = Value::Null;
    assert!(pages::shelves(&empty).is_empty());
    assert!(pages::album("a", &empty).tracks.is_empty());
    assert!(pages::artist("a", &empty).top_songs.is_empty());
    assert!(pages::search(&empty).top.is_empty());
    assert!(pages::more_tracks(&empty).0.is_empty());
    assert!(panel::radio("a", &empty).candidates.is_empty());
}
