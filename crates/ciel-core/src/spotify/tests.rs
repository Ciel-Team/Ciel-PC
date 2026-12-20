use std::cell::RefCell;

use super::*;

fn song(name: &str) -> Value {
    json!({
        "uri": "spotify:track:1",
        "name": name,
        "trackDuration": { "totalMilliseconds": 299560 },
        "contentRating": { "label": "EXPLICIT" },
        "artists": { "items": [{ "profile": { "name": "Radiohead" } }] },
        "albumOfTrack": { "name": "OK Computer", "coverArt": { "sources": [
            { "url": "large", "width": 640 }, { "url": "small", "width": 64 },
        ] } },
    })
}

#[test]
fn reads_a_playlist_to_its_end() {
    let asked = RefCell::new(Vec::new());
    let ask = |operation: &str, about: Value| {
        let from = about["offset"].as_u64();
        asked.borrow_mut().push((operation.to_owned(), from));
        let podcast = json!({ "uri": "spotify:episode:1", "name": "Talk" });
        let items = match from {
            Some(0) => vec![song("Let Down"), podcast],
            _ => vec![song("Lucky")],
        };
        let items = items.into_iter();
        let items: Vec<Value> = items
            .map(|data| json!({ "itemV2": { "data": data } }))
            .collect();
        Ok(json!({ "data": { "playlistV2": {
            "name": "Mine",
            "content": { "items": items, "totalCount": 3 },
        } } }))
    };
    let page = playlist(ask, "abc").unwrap();
    assert_eq!((&*page.data.title, &*page.data.meta), ("Mine", "3 songs"));
    assert_eq!(page.data.tracks.len(), 1, "the podcast is left out");
    let read = &page.data.tracks[0];
    assert_eq!(read.artist_line(), "Radiohead");
    assert_eq!(read.duration_sec, Some(299.56));
    assert_eq!(read.thumbnail.as_deref(), Some("large"));
    assert!(read.explicit);
    let rest = more(ask, &page.next.unwrap()).unwrap();
    assert_eq!(rest.data[0].title, "Lucky");
    assert_eq!(rest.next, None);
    let offsets = [0, 2].map(|from| ("fetchPlaylist".to_owned(), Some(from)));
    assert_eq!(asked.into_inner(), offsets);
}

#[test]
fn lists_liked_songs_and_only_playlists() {
    let row = |kind: &str| {
        let data = json!({ "__typename": kind, "name": "Mine" });
        json!({ "item": { "_uri": "spotify:playlist:abc", "data": data } })
    };
    let library = json!({ "items": [row("Playlist"), row("NotFound")], "totalCount": 2 });
    let said = json!({ "data": { "me": { "libraryV3": library } } });
    let cards = playlists(|_, _| Ok(said.clone())).unwrap();
    let ids: Vec<&str> = cards.iter().map(|card| &*card.id).collect();
    assert_eq!(ids, [LIKED, "abc"]);

    let liked = json!({ "track": { "_uri": "spotify:track:2", "data": song("Lucky") } });
    assert_eq!(track(&liked).unwrap().video_id, "spotify:track:2");
}

#[test]
fn notices_when_nobody_is_signed_in() {
    let nobody = |_: &str, _: Value| Ok(json!({ "data": { "me": null } }));
    assert!(name(nobody).unwrap_err().is::<SignedOut>());
    assert!(playlists(nobody).unwrap_err().is::<SignedOut>());
    assert!(playlist(nobody, LIKED).err().unwrap().is::<SignedOut>());
}
