//! Playlists read from another service's account. Its script, run in its own web page,
//! answers in one shape for every service; this reads that shape.

use anyhow::{Context, Result};
use serde_json::{Value, json};

use crate::model::{Item, Kind, Named, Track};

/// The account's name. Some services give none.
pub fn name(ask: impl Fn(&str, Value) -> Result<Value>) -> Result<String> {
    Ok(ask("me", json!({}))?["name"]
        .as_str()
        .unwrap_or_default()
        .to_owned())
}

/// Liked Songs or the library first, then every playlist.
pub fn lists(ask: impl Fn(&str, Value) -> Result<Value>) -> Result<Vec<Item>> {
    let said = ask("lists", json!({}))?;
    let rows = said["lists"].as_array();
    let rows = rows.context("the service didn’t give your playlists")?;
    Ok(rows.iter().filter_map(card).collect())
}

/// Every song in a list, a page at a time. Ids carry `service`'s mark.
pub fn songs(
    service: &str,
    id: &str,
    ask: impl Fn(&str, Value) -> Result<Value>,
) -> Result<Vec<Track>> {
    let mut found = Vec::new();
    let mut from = 0;
    loop {
        let said = ask("songs", json!({"id": id, "from": from}))?;
        let rows = said["songs"].as_array();
        let rows = rows.context("the service didn’t give this playlist")?;
        found.extend(rows.iter().filter_map(|row| track(service, row)));
        match said["next"].as_u64() {
            Some(next) if next > from => from = next,
            _ => return Ok(found),
        }
    }
}

fn card(row: &Value) -> Option<Item> {
    let id = row["id"].as_str()?;
    let title = match id {
        "liked" => "Liked Songs",
        "library" => "Library Songs",
        _ => row["title"].as_str().filter(|title| !title.is_empty())?,
    };
    Some(Item {
        kind: Kind::Playlist,
        id: id.into(),
        title: title.into(),
        thumbnail: row["picture"].as_str().map(str::to_owned),
        ..Item::default()
    })
}

/// A song with no title can't be searched for.
fn track(service: &str, row: &Value) -> Option<Track> {
    let word = |name: &str| row[name].as_str().filter(|word| !word.is_empty());
    let named = |name: &str| Named {
        name: name.into(),
        id: None,
    };
    Some(Track {
        video_id: format!("{service}:{}", word("id")?),
        title: word("title")?.into(),
        artists: word("artist").map(named).into_iter().collect(),
        album: word("album").map(named),
        duration_sec: row["seconds"].as_f64(),
        ..Track::default()
    })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn row(id: &str, title: &str) -> Value {
        json!({"id": id, "title": title, "artist": "X", "album": null, "seconds": 200})
    }

    #[test]
    fn every_page_is_read_and_untitled_songs_are_skipped() {
        let found = songs("deezer", "7", |_, asked| {
            Ok(match asked["from"].as_u64() {
                Some(0) => json!({"songs": [row("1", "A"), row("2", "")], "next": 2}),
                _ => json!({"songs": [row("3", "C")], "next": null}),
            })
        })
        .unwrap();
        let ids: Vec<&str> = found.iter().map(|song| song.video_id.as_str()).collect();
        assert_eq!(ids, ["deezer:1", "deezer:3"]);
        assert_eq!(found[0].duration_sec, Some(200.0));
        assert_eq!(found[0].artists[0].name, "X");
    }

    #[test]
    fn a_playlist_with_no_name_is_left_out() {
        let found = lists(|_, _| {
            Ok(json!({"lists": [{"id": "1", "title": ""}, {"id": "2", "title": "Road"}]}))
        });
        assert_eq!(found.unwrap().len(), 1);
    }

    #[test]
    fn a_page_that_does_not_move_on_ends_the_list() {
        let found = songs("deezer", "7", |_, _| {
            Ok(json!({"songs": [row("1", "A")], "next": 0}))
        });
        assert_eq!(found.unwrap().len(), 1);
    }

    #[test]
    fn the_app_names_the_liked_and_library_lists() {
        let found = lists(|_, _| {
            Ok(json!({"lists": [
                {"id": "liked", "title": "", "picture": null},
                {"id": "library", "title": "", "picture": null},
                {"id": "7", "title": "Road", "picture": "https://x/p.jpg"}]}))
        })
        .unwrap();
        let titles: Vec<&str> = found.iter().map(|list| list.title.as_str()).collect();
        assert_eq!(titles, ["Liked Songs", "Library Songs", "Road"]);
        assert_eq!(found[2].thumbnail.as_deref(), Some("https://x/p.jpg"));
    }

    #[test]
    fn an_account_may_have_no_name() {
        let ask = |asked: &str, _| {
            assert_eq!(asked, "me");
            Ok(json!({"name": "Sam"}))
        };
        assert_eq!(name(ask).unwrap(), "Sam");
        assert_eq!(name(|_, _| Ok(json!({}))).unwrap(), "");
    }

    #[test]
    fn a_reply_of_another_shape_is_an_error() {
        assert!(lists(|_, _| Ok(json!({}))).is_err());
        assert!(songs("deezer", "7", |_, _| Ok(json!({}))).is_err());
    }
}
