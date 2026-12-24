//! What a song, an album or a page is. The names match the files version 2 saves.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Song,
    Video,
    Album,
    Playlist,
    Artist,
    Episode,
    Podcast,
    #[default]
    Unknown,
}

/// An artist or an album, with its page's id when YouTube links the name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Named {
    pub name: String,
    pub id: Option<String>,
}

/// Anything a shelf, a grid or a search can hold.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub kind: Kind,
    /// A video id for songs and videos, a page id for the rest.
    pub id: String,
    pub title: String,
    /// The second line, as YouTube words it.
    pub subtitle: String,
    pub artists: Vec<Named>,
    pub album: Option<Named>,
    pub thumbnail: Option<String>,
    /// Artwork shaped like a video rather than a square.
    pub wide: bool,
    pub duration_sec: Option<f64>,
    pub explicit: bool,
}

impl Item {
    /// A song as a card.
    pub fn song(track: &Track) -> Self {
        Self {
            kind: Kind::Song,
            id: track.video_id.clone(),
            title: track.title.clone(),
            subtitle: track.artist_line(),
            artists: track.artists.clone(),
            album: track.album.clone(),
            thumbnail: track.thumbnail.clone(),
            wide: false,
            duration_sec: track.duration_sec,
            explicit: track.explicit,
        }
    }

    /// The item as a song to play, if it is one.
    pub fn track(&self) -> Option<Track> {
        matches!(self.kind, Kind::Song | Kind::Video | Kind::Episode).then(|| Track {
            video_id: self.id.clone(),
            title: self.title.clone(),
            artists: self.artists.clone(),
            album: self.album.clone(),
            duration_sec: self.duration_sec,
            explicit: self.explicit,
            thumbnail: self.thumbnail.clone(),
            ..Track::default()
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    Tracks,
    Square,
    Video,
    Circle,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub browse_id: String,
    pub params: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shelf {
    pub title: String,
    /// Small text above the title.
    pub strapline: Option<String>,
    pub layout: Layout,
    pub items: Vec<Item>,
    pub see_all: Option<Link>,
}

/// A song in a list or in the queue.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Track {
    pub video_id: String,
    pub title: String,
    pub artists: Vec<Named>,
    pub album: Option<Named>,
    pub duration_sec: Option<f64>,
    pub explicit: bool,
    pub thumbnail: Option<String>,
    /// Its number on the album.
    pub index: Option<u32>,
    /// "19M plays", where YouTube shows it.
    pub plays: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub removal: Option<Removal>,
    /// What "Remove from history" sends, on the history page only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history_token: Option<String>,
}

impl Track {
    #[cfg(test)]
    pub(crate) fn named(id: &str, title: &str, artist: &str) -> Self {
        let name = artist.to_owned();
        Self {
            video_id: id.into(),
            title: title.into(),
            artists: vec![Named { name, id: None }],
            ..Self::default()
        }
    }

    pub fn artist_line(&self) -> String {
        let names: Vec<&str> = self.artists.iter().map(|a| a.name.as_str()).collect();
        names.join(", ")
    }
}

/// How to take a row out of a playlist the account can edit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Removal {
    pub playlist_id: String,
    pub set_video_id: String,
}

/// An album or a playlist.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListPage {
    pub id: String,
    pub title: String,
    /// "Album • 1997".
    pub subtitle: String,
    /// "12 songs • 53 minutes".
    pub meta: String,
    pub description: Option<String>,
    pub thumbnail: Option<String>,
    pub artists: Vec<Named>,
    pub explicit: bool,
    /// Whether the library holds this list, when YouTube offers to save it.
    pub library: Option<Saved>,
    pub tracks: Vec<Track>,
    /// The list that plays the whole album.
    #[serde(default)]
    pub playlist_id: Option<String>,
    #[serde(default)]
    pub more: Vec<Shelf>,
    /// The account made it, so its name and words can be changed.
    #[serde(default)]
    pub owned: bool,
}

impl ListPage {
    /// Album songs carry no artist or cover of their own, so they take the album's.
    pub fn credit_songs(&mut self) {
        let named = Named {
            name: self.title.clone(),
            id: Some(self.id.clone()),
        };
        for track in &mut self.tracks {
            if track.artists.is_empty() {
                track.artists.clone_from(&self.artists);
            }
            if track.thumbnail.is_none() {
                track.thumbnail.clone_from(&self.thumbnail);
            }
            if track.album.is_none() {
                track.album = Some(named.clone());
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    pub playlist_id: String,
    pub saved: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistPage {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub hero_image: Option<String>,
    /// "1.2M monthly audience", or how many subscribers.
    #[serde(default)]
    pub audience: Option<String>,
    /// Whether the signed-in account follows them.
    #[serde(default)]
    pub subscribed: bool,
    pub top_songs: Vec<Track>,
    pub top_songs_see_all: Option<Link>,
    pub shelves: Vec<Shelf>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Category {
    pub title: String,
    /// `rgb(r, g, b)`.
    pub color: String,
    pub link: Link,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CategoryGroup {
    pub title: String,
    pub categories: Vec<Category>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SearchResults {
    /// The best match, then the first of each kind.
    pub top: Vec<Item>,
    pub songs: Vec<Item>,
    pub artists: Vec<Item>,
    pub albums: Vec<Item>,
    pub playlists: Vec<Item>,
    pub videos: Vec<Item>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Suggestions {
    pub queries: Vec<Completion>,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Completion {
    pub text: String,
    /// The part already typed, then the part suggested.
    pub typed: String,
    pub rest: String,
}

/// A See All page, a mood, a genre, or a part of the library.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BrowsePage {
    pub title: String,
    pub shelves: Vec<Shelf>,
    pub grid: Vec<Item>,
    pub tracks: Vec<Track>,
}

/// A song a radio offers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub track: Track,
    /// A music video rather than the song itself.
    pub is_video: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Radio {
    pub candidates: Vec<Candidate>,
    pub seed_is_video: bool,
}
