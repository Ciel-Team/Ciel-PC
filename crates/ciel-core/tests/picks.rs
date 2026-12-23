//! Home's "Picked for you", built the way the web app builds it.

use ciel_core::{
    model::{ArtistPage, Item, Kind, Layout, Named, Shelf, Track},
    moods::MOODS,
    picks::{self, PickKind},
};

fn item(kind: Kind, id: &str, title: &str, subtitle: &str) -> Item {
    Item {
        kind,
        id: id.into(),
        title: title.into(),
        subtitle: subtitle.into(),
        ..Default::default()
    }
}

fn shelf(items: Vec<Item>) -> Shelf {
    Shelf {
        title: "Mixed for you".into(),
        strapline: None,
        layout: Layout::Square,
        items,
        see_all: None,
    }
}

fn artist(id: &str, name: &str, albums: Vec<Item>) -> ArtistPage {
    ArtistPage {
        id: id.into(),
        name: name.into(),
        description: None,
        hero_image: None,
        audience: None,
        subscribed: false,
        top_songs: vec![Track {
            video_id: format!("{id}-song"),
            ..Default::default()
        }],
        top_songs_see_all: None,
        shelves: albums.into_iter().map(|album| shelf(vec![album])).collect(),
    }
}

#[test]
fn picks_come_in_todays_order() {
    let feed = [shelf(vec![
        item(Kind::Playlist, "VLRDTMAK1", "My Supermix", ""),
        item(Kind::Playlist, "RDTMAK2", "Discover Mix", ""),
        item(Kind::Playlist, "RDTMAK3", "New Release Mix", ""),
        item(Kind::Playlist, "PL9", "Not a mix", ""),
    ])];
    let artists = [
        artist(
            "UC1",
            "Older",
            vec![item(Kind::Album, "A1", "Old", "Album • 2019")],
        ),
        artist(
            "UC2",
            "Newer",
            vec![item(Kind::Album, "A2", "New", "Single • 2024")],
        ),
    ];
    let picks = picks::build(&feed, &[], &artists, &MOODS[0]);
    let kinds: Vec<PickKind> = picks.iter().map(|pick| pick.kind).collect();
    use PickKind::*;
    assert_eq!(kinds, [Release, Personal, Mood, Similar, Mix, Discovery]);
    assert_eq!(picks[0].eyebrow, "New from Newer");
    assert_eq!(picks[1].id.as_deref(), Some("VLRDTMAK1"));
    // The release's artist isn't featured again.
    assert_eq!(picks[3].title, "Older & Similar");
    assert!(!picks[2].subtitle.is_empty());
}

#[test]
fn featured_artists_come_from_history_first() {
    let played = Track {
        artists: vec![Named {
            name: "A".into(),
            id: Some("UCa".into()),
        }],
        ..Default::default()
    };
    let mut song = item(Kind::Song, "v", "Song", "");
    song.artists = vec![Named {
        name: "B".into(),
        id: Some("UCb".into()),
    }];
    let feed = [shelf(vec![
        song,
        item(Kind::Artist, "UCc", "C", ""),
        item(Kind::Artist, "UCd", "D", ""),
    ])];
    assert_eq!(
        picks::artists(std::slice::from_ref(&played), &[], &feed),
        ["UCa", "UCb", "UCc", "UCd"]
    );
    // Little played, so the welcome's picks lead; with more played, they follow it.
    let chosen = ["UCz".to_owned()];
    assert_eq!(
        picks::artists(std::slice::from_ref(&played), &chosen, &feed),
        ["UCz", "UCa", "UCb", "UCc", "UCd"]
    );
    let many = vec![played; picks::FEW_PLAYED];
    assert_eq!(
        picks::artists(&many, &chosen, &feed),
        ["UCa", "UCz", "UCb", "UCc", "UCd"]
    );
}
