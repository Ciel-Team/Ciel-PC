//! Every request made to YouTube Music.

use std::collections::HashSet;

use anyhow::{Result, bail};
use serde_json::{Value, json};

use super::{
    YouTube, pages, panel,
    read::{find, find_all},
    regions::Feed,
};
use crate::apple::name_key;
use crate::model::{
    ArtistPage, BrowsePage, CategoryGroup, Item, Kind, Link, ListPage, Radio, SearchResults,
    Suggestions, Track,
};

/// How many of an artist's top songs are listed.
const TOP_SONGS: usize = 20;
const ONLY_SONGS: &str = "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D";
const ONLY_VIDEOS: &str = "EgWKAQIQAWoKEAkQChAFEAMQBA%3D%3D";
const ONLY_ALBUMS: &str = "EgWKAQIYAWoKEAkQChAFEAMQBA%3D%3D";
const ONLY_PLAYLISTS: &str = "EgWKAQIoAWoKEAkQChAFEAMQBA==";
const ONLY_ARTISTS: &str = "EgWKAQIgAWoKEAkQBRAKEAMQBA%3D%3D";
/// The same on YouTube's own site.
const SITE_VIDEOS: &str = "EgIQAQ==";

/// One part of something long. `next` asks for the part after it.
pub struct Part<T> {
    pub data: T,
    pub next: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Library {
    /// YouTube has no "recently added", so this is the listening history.
    Recent,
    Artists,
    Albums,
    Songs,
    MadeForYou,
    Playlists,
}

impl Library {
    pub fn title(self) -> &'static str {
        self.about().0
    }

    fn about(self) -> (&'static str, &'static str) {
        match self {
            Self::Recent => ("Recently Played", "FEmusic_history"),
            Self::Artists => ("Artists", "FEmusic_library_corpus_track_artists"),
            Self::Albums => ("Albums", "FEmusic_liked_albums"),
            Self::Songs => ("Songs", "FEmusic_liked_videos"),
            Self::MadeForYou => ("Made for You", "FEmusic_mixed_for_you"),
            Self::Playlists => ("All Playlists", "FEmusic_liked_playlists"),
        }
    }
}

impl YouTube {
    pub(super) fn page(&self, id: &str) -> Result<Value> {
        self.call("browse", json!({ "browseId": id }))
    }

    pub(super) fn next_part(&self, token: &str) -> Result<Value> {
        self.call("browse", json!({ "continuation": token }))
    }

    /// The countries asked for, or the one YouTube sees this computer in.
    pub(crate) fn countries(&self, chosen: &[String]) -> Vec<String> {
        match chosen {
            [] => vec![self.country.clone()],
            _ => chosen.to_vec(),
        }
    }

    /// Home, as the given countries see it; their shelves are merged.
    pub fn home(&self, countries: &[String]) -> Result<Feed> {
        Feed::read(&self.countries(countries), |country| {
            self.in_country(country).page("FEmusic_home")
        })
    }

    /// Home through one of its filters.
    pub fn home_chip(&self, countries: &[String], params: &str) -> Result<Feed> {
        Feed::read(&self.countries(countries), |country| {
            let body = json!({ "browseId": "FEmusic_home", "params": params });
            self.in_country(country).call("browse", body)
        })
    }

    pub fn more_home(&self, feed: &Feed) -> Result<Feed> {
        feed.read_next(|country, token| self.in_country(country).next_part(token))
    }

    pub fn explore(&self, countries: &[String]) -> Result<Feed> {
        Feed::read(&self.countries(countries), |country| {
            self.in_country(country).page("FEmusic_explore")
        })
    }

    pub fn new_releases(&self, countries: &[String]) -> Result<Feed> {
        Feed::read(&self.countries(countries), |country| {
            self.in_country(country).page("FEmusic_new_releases")
        })
    }

    pub fn categories(&self) -> Result<Vec<CategoryGroup>> {
        Ok(pages::categories(&self.page("FEmusic_moods_and_genres")?))
    }

    pub fn search(&self, query: &str) -> Result<SearchResults> {
        let reply = self.call("search", json!({ "query": query }))?;
        Ok(pages::search(&reply))
    }

    /// Real artists only, one for each name, for the welcome screen's picker.
    pub fn search_artists(&self, query: &str) -> Result<Vec<Item>> {
        let reply = self.call("search", json!({ "query": query, "params": ONLY_ARTISTS }))?;
        let mut seen = HashSet::new();
        Ok(pages::found_items(&reply)
            .into_iter()
            .filter(|item| item.kind == Kind::Artist && established(&item.subtitle))
            .filter(|item| seen.insert(name_key(&item.title)))
            .collect())
    }

    /// The most played artists on YouTube Music's charts, for the picker before anything is typed.
    pub fn top_artists(&self) -> Result<Vec<Item>> {
        let shelves = pages::shelves(&self.page("FEmusic_charts")?);
        let items = shelves.into_iter().flat_map(|shelf| shelf.items);
        Ok(items.filter(|item| item.kind == Kind::Artist).collect())
    }

    pub fn search_songs(&self, query: &str) -> Result<Vec<Track>> {
        self.search_only(query, ONLY_SONGS)
    }

    pub fn search_playlists(&self, query: &str) -> Result<Vec<Item>> {
        let reply = self.call(
            "search",
            json!({ "query": query, "params": ONLY_PLAYLISTS }),
        )?;
        Ok(pages::found_items(&reply)
            .into_iter()
            .filter(|item| item.kind == Kind::Playlist)
            .collect())
    }

    pub fn search_albums(&self, query: &str) -> Result<Vec<Item>> {
        let reply = self.call("search", json!({ "query": query, "params": ONLY_ALBUMS }))?;
        Ok(pages::found_items(&reply)
            .into_iter()
            .filter(|item| item.kind == Kind::Album)
            .collect())
    }

    pub fn search_videos(&self, query: &str) -> Result<Vec<Track>> {
        self.search_only(query, ONLY_VIDEOS)
    }

    /// Searches YouTube itself, beyond what YouTube Music lists.
    pub fn search_site(&self, query: &str) -> Result<Vec<Track>> {
        let reply = self.ask_site("search", json!({ "query": query, "params": SITE_VIDEOS }))?;
        Ok(pages::site_videos(&reply))
    }

    /// Whether YouTube says, under "How this was made", that a video was made with AI.
    pub fn labels_ai(&self, id: &str) -> Result<bool> {
        let reply = self.ask_site("next", json!({ "videoId": id }))?;
        let sections = find_all(&reply, "howThisWasMadeSectionViewModel");
        let mut sections = sections.into_iter().map(Value::to_string);
        Ok(sections.any(|section| section.contains("answer/15447836")))
    }

    fn search_only(&self, query: &str, kind: &str) -> Result<Vec<Track>> {
        let reply = self.call("search", json!({ "query": query, "params": kind }))?;
        Ok(pages::found_tracks(&reply))
    }

    pub fn suggestions(&self, typed: &str) -> Result<Suggestions> {
        let reply = self.call("music/get_search_suggestions", json!({ "input": typed }))?;
        Ok(pages::suggestions(&reply))
    }

    pub fn album(&self, id: &str) -> Result<ListPage> {
        let mut page = pages::album(id, &self.page(id)?);
        // YouTube answers for albums it no longer has too, with nothing in it.
        if page.title.is_empty() && page.tracks.is_empty() {
            bail!("YouTube Music doesn’t have this album any more.");
        }
        page.credit_songs();
        Ok(page)
    }

    /// The artist's page lists five songs, so its "Top songs" playlist fills the list out.
    pub fn artist(&self, id: &str) -> Result<ArtistPage> {
        let mut page = pages::artist(id, &self.page(id)?);
        let full = page
            .top_songs_see_all
            .as_ref()
            .filter(|link| link.browse_id.starts_with("VL"))
            .and_then(|link| self.playlist(&link.browse_id).ok());
        if let Some(full) = full.filter(|full| full.data.tracks.len() > page.top_songs.len()) {
            page.top_songs = full.data.tracks;
            page.top_songs.truncate(TOP_SONGS);
        }
        Ok(page)
    }

    pub fn playlist(&self, id: &str) -> Result<Part<ListPage>> {
        let page_id = match id.starts_with("VL") {
            true => id.to_owned(),
            false => format!("VL{id}"),
        };
        let reply = self.page(&page_id)?;
        Ok(Part {
            data: pages::playlist(id, &reply),
            next: pages::more_tracks(&reply).1,
        })
    }

    pub fn more_tracks(&self, token: &str) -> Result<Part<Vec<Track>>> {
        let (data, next) = pages::more_tracks(&self.next_part(token)?);
        // YouTube often offers one more part than it has.
        let next = next.filter(|_| !data.is_empty());
        Ok(Part { data, next })
    }

    /// Whatever a "See All", a mood or a genre leads to.
    pub fn browse(&self, link: &Link) -> Result<Part<BrowsePage>> {
        let mut body = json!({ "browseId": link.browse_id });
        if let Some(params) = &link.params {
            body["params"] = json!(params);
        }
        Ok(part(&self.call("browse", body)?))
    }

    pub fn more_browse(&self, token: &str) -> Result<Part<BrowsePage>> {
        Ok(part(&self.next_part(token)?))
    }

    pub fn library(&self, section: Library) -> Result<Part<BrowsePage>> {
        let (title, id) = section.about();
        let mut part = part(&self.page(id)?);
        part.data.title = title.to_owned();
        Ok(part)
    }

    /// What YouTube Music would play after this song.
    pub fn radio(&self, id: &str) -> Result<Radio> {
        let reply = self.call(
            "next",
            json!({ "videoId": id, "playlistId": format!("RDAMVM{id}"), "params": "wAEB" }),
        )?;
        Ok(panel::radio(id, &reply))
    }

    /// `Some(true)` for liked, `Some(false)` for disliked.
    pub fn like(&self, id: &str) -> Result<Option<bool>> {
        let reply = self.call("next", json!({ "videoId": id }))?;
        let button = find(&reply["playerOverlays"], "likeButtonRenderer");
        Ok(match button["likeStatus"].as_str() {
            Some("LIKE") => Some(true),
            Some("DISLIKE") => Some(false),
            _ => None,
        })
    }

    pub fn set_like(&self, id: &str, like: Option<bool>) -> Result<()> {
        self.rate(json!({ "videoId": id }), like)
    }

    /// Adds an album or a playlist to the library, or takes it out.
    pub fn set_saved(&self, playlist_id: &str, saved: bool) -> Result<()> {
        self.rate(json!({ "playlistId": playlist_id }), saved.then_some(true))
    }

    /// Subscribes to an artist's channel, which is how YouTube Music follows one.
    pub fn set_followed(&self, channel_id: &str, followed: bool) -> Result<()> {
        self.must_be_signed_in()?;
        let endpoint = match followed {
            true => "subscription/subscribe",
            false => "subscription/unsubscribe",
        };
        self.call(endpoint, json!({ "channelIds": [channel_id] }))?;
        Ok(())
    }

    fn rate(&self, target: Value, like: Option<bool>) -> Result<()> {
        self.must_be_signed_in()?;
        let endpoint = match like {
            Some(true) => "like/like",
            Some(false) => "like/dislike",
            None => "like/removelike",
        };
        self.call(endpoint, json!({ "target": target }))?;
        Ok(())
    }
}

fn part(reply: &Value) -> Part<BrowsePage> {
    let data = pages::browse(reply);
    let empty = data.shelves.is_empty() && data.grid.is_empty() && data.tracks.is_empty();
    Part {
        data,
        next: pages::next_browse(reply).filter(|_| !empty),
    }
}

/// As the phone tells them apart: an official artist page shows a monthly audience, a
/// channel named after a star a handful of subscribers.
fn established(subtitle: &str) -> bool {
    let text = subtitle.to_lowercase();
    if text.contains("monthly audience") {
        return true;
    }
    let Some((before, _)) = text.split_once(" subscriber") else {
        return false;
    };
    let count = before.split_whitespace().next_back().unwrap_or_default();
    let scale = match count.chars().last() {
        Some('k') => 1e3,
        Some('m') => 1e6,
        Some('b') => 1e9,
        _ => 1.0,
    };
    let number = count.trim_end_matches(['k', 'm', 'b']).parse::<f64>();
    number.is_ok_and(|number| number * scale >= 100_000.0)
}

#[cfg(test)]
mod tests {
    use super::established;

    #[test]
    fn a_fan_channel_is_not_an_artist() {
        assert!(established("Artist • 93.1M monthly audience"));
        assert!(established("Artist • 2.4M subscribers"));
        assert!(established("100K subscribers"));
        assert!(!established("Artist • 812 subscribers"));
        assert!(!established("Artist • 99.9K subscribers"));
        assert!(!established("Artist"));
    }
}
