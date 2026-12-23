//! Reads one row, tile or shelf.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::read::{
    artwork, filled, find, is_explicit, is_wide, link, list, raw_text, runs, seconds, string, text,
};
use crate::{
    ai_music,
    model::{Item, Kind, Layout, Link, Named, Removal, Shelf, Track},
};

static PLAYS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(plays|views)$").unwrap());

/// A row or a tile; `None` for anything else YouTube puts among them.
pub fn item(node: &Value) -> Option<Item> {
    if let Some(row) = node.get("musicResponsiveListItemRenderer") {
        return row_item(row);
    }
    node.get("musicTwoRowItemRenderer").and_then(tile)
}

pub fn items(nodes: &Value) -> Vec<Item> {
    let shown = |item: &Item| {
        let album = item.album.as_ref().map_or("", |a| a.name.as_str());
        !ai_music::hidden(
            &item.id,
            &item.title,
            &item.subtitle,
            &item.artists,
            album,
            item.kind == Kind::Artist,
        )
    };
    list(nodes).iter().filter_map(item).filter(shown).collect()
}

pub fn tracks(nodes: &Value) -> Vec<Track> {
    list(nodes)
        .iter()
        .filter_map(track)
        .filter(|t| !ai_hidden(t))
        .collect()
}

/// Applies the "Hide AI music" setting and the user's reports.
pub fn ai_hidden(track: &Track) -> bool {
    let album = track.album.as_ref().map_or("", |a| a.name.as_str());
    let (id, names) = (&track.video_id, track.artist_line());
    ai_music::hidden(id, &track.title, &names, &track.artists, album, false)
}

fn track(node: &Value) -> Option<Track> {
    let row = node.get("musicResponsiveListItemRenderer")?;
    let kind = row_kind(row);
    if !matches!(kind, Some(Kind::Song | Kind::Video)) {
        return None;
    }
    let mut lines = list(&row["flexColumns"]).iter().map(column).map(text);
    let menu = &row["menu"];
    Some(Track {
        video_id: video_id(row, kind)?,
        title: raw_text(flex(row, 0)),
        artists: linked(flex(row, 1), "UC"),
        album: album(row, kind),
        duration_sec: duration(row, kind),
        explicit: is_explicit(&row["badges"]),
        thumbnail: artwork(row),
        index: text(&row["index"]).parse().ok(),
        plays: lines
            .find(|line| PLAYS.is_match(line))
            .or_else(|| views(row)),
        removal: removal(menu),
        history_token: history_token(menu),
    })
}

fn column(node: &Value) -> &Value {
    let holder = node.as_object().and_then(|entries| entries.values().next());
    holder.map_or(&Value::Null, |holder| &holder["text"])
}

fn flex(row: &Value, at: usize) -> &Value {
    column(&row["flexColumns"][at])
}

fn page_type(endpoint: &Value) -> Option<&str> {
    let configs = &endpoint["browseEndpoint"]["browseEndpointContextSupportedConfigs"];
    configs["browseEndpointContextMusicConfig"]["pageType"].as_str()
}

fn row_kind(row: &Value) -> Option<Kind> {
    const EPISODE: &str = "MUSIC_PAGE_TYPE_NON_MUSIC_AUDIO_TRACK_PAGE";
    let columns = || list(&row["flexColumns"]).iter().map(column);
    let page = page_type(&row["navigationEndpoint"]).or_else(|| {
        let mut links = columns()
            .flat_map(runs)
            .map(|run| &run["navigationEndpoint"]);
        links
            .any(|link| page_type(link) == Some(EPISODE))
            .then_some(EPISODE)
    });
    match page {
        Some("MUSIC_PAGE_TYPE_ALBUM") => Some(Kind::Album),
        Some("MUSIC_PAGE_TYPE_PLAYLIST") => Some(Kind::Playlist),
        Some(
            "MUSIC_PAGE_TYPE_ARTIST"
            | "MUSIC_PAGE_TYPE_USER_CHANNEL"
            | "MUSIC_PAGE_TYPE_LIBRARY_ARTIST",
        ) => Some(Kind::Artist),
        Some(EPISODE) => Some(Kind::Episode),
        Some("MUSIC_PAGE_TYPE_PODCAST_SHOW_DETAIL_PAGE") => Some(Kind::Podcast),
        _ if columns().nth(1).is_none() => None,
        _ => match video_type(&runs(flex(row, 0)).first()?["navigationEndpoint"])? {
            "MUSIC_VIDEO_TYPE_UGC" | "MUSIC_VIDEO_TYPE_OMV" => Some(Kind::Video),
            "MUSIC_VIDEO_TYPE_ATV" => Some(Kind::Song),
            _ => None,
        },
    }
}

/// YouTube's name for the kind of recording: ATV is the song itself, the rest are videos.
pub fn video_type(endpoint: &Value) -> Option<&str> {
    let configs = &endpoint["watchEndpoint"]["watchEndpointMusicSupportedConfigs"];
    configs["watchEndpointMusicConfig"]["musicVideoType"].as_str()
}

fn video_id(row: &Value, kind: Option<Kind>) -> Option<String> {
    let own = string(&row["playlistItemData"]["videoId"]);
    if kind == Some(Kind::Video) {
        return own;
    }
    own.or_else(|| string(&row["navigationEndpoint"]["watchEndpoint"]["videoId"]))
}

/// The names in a line that lead to a page whose id starts with `prefix`.
pub fn linked(line: &Value, prefix: &str) -> Vec<Named> {
    let names = runs(line).iter().filter_map(|run| {
        let id = string(&run["navigationEndpoint"]["browseEndpoint"]["browseId"])?;
        let name = string(&run["text"]).and_then(filled)?;
        id.starts_with(prefix)
            .then_some(Named { name, id: Some(id) })
    });
    names.collect()
}

fn album(row: &Value, kind: Option<Kind>) -> Option<Named> {
    let find_in = |at| linked(flex(row, at), "MPR").into_iter().next();
    if kind != Some(Kind::Song) {
        return None;
    }
    find_in(1).or_else(|| find_in(2))
}

fn duration(row: &Value, kind: Option<Kind>) -> Option<f64> {
    if !matches!(kind, Some(Kind::Song | Kind::Video)) {
        return None;
    }
    let last = |line: &Value| {
        let mut words = runs(line).iter().rev();
        words.find_map(|run| seconds(run["text"].as_str()?))
    };
    last(flex(row, 1)).or_else(|| last(column(&row["fixedColumns"][0])))
}

fn views(row: &Value) -> Option<String> {
    let mut words = runs(flex(row, 1)).iter();
    words.find_map(|run| string(&run["text"]).filter(|word| word.contains(" views")))
}

fn row_item(row: &Value) -> Option<Item> {
    let kind = row_kind(row);
    let page = link(&row["navigationEndpoint"]).map(|link| link.browse_id);
    let id = match kind {
        Some(Kind::Song | Kind::Video | Kind::Episode) => video_id(row, kind).or(page),
        _ => page,
    }?;
    // The library lists artists under its own ids: `MPLA` followed by the artist's id.
    let id = match id.strip_prefix("MPLA") {
        Some(own) if own.starts_with("UC") => own.to_owned(),
        _ => id,
    };
    let second = flex(row, 1);
    let artists: Vec<Named> = match kind {
        Some(Kind::Song | Kind::Video) => linked(second, "UC"),
        Some(Kind::Album | Kind::Playlist) => linked(second, "UC").into_iter().take(1).collect(),
        _ => Vec::new(),
    };
    let album = album(row, kind);
    let names: Vec<&str> = artists.iter().map(|a| a.name.as_str()).collect();
    let names = names.join(", ");
    let subtitle = match kind {
        Some(Kind::Artist) => text(second),
        Some(Kind::Song) => joined(names, album.as_ref().map(|a| a.name.clone())),
        Some(Kind::Video) => joined(names, views(row)),
        _ => names,
    };
    Some(Item {
        kind: kind.unwrap_or_else(|| kind_by_id(&id)),
        title: raw_text(flex(row, 0)),
        subtitle,
        artists,
        album,
        thumbnail: artwork(row),
        wide: kind == Some(Kind::Video) || is_wide(row),
        duration_sec: duration(row, kind),
        explicit: is_explicit(&row["badges"]),
        id,
    })
}

fn joined(first: String, second: Option<String>) -> String {
    let parts: Vec<String> = [Some(first), second]
        .into_iter()
        .flatten()
        .filter_map(filled)
        .collect();
    parts.join(" • ")
}

pub fn kind_by_id(id: &str) -> Kind {
    match id {
        _ if id.starts_with("MPREb_") => Kind::Album,
        _ if id.starts_with("VL") || id.starts_with("PL") => Kind::Playlist,
        _ if id.starts_with("UC") => Kind::Artist,
        _ => Kind::Unknown,
    }
}

fn tile(tile: &Value) -> Option<Item> {
    let endpoint = &tile["navigationEndpoint"];
    let id = link(endpoint)
        .map(|link| link.browse_id)
        .or_else(|| string(&endpoint["watchEndpoint"]["videoId"]))?;
    let subtitle = &tile["subtitle"];
    let kind = match page_type(endpoint) {
        Some("MUSIC_PAGE_TYPE_ARTIST") => Kind::Artist,
        Some("MUSIC_PAGE_TYPE_PLAYLIST") => Kind::Playlist,
        Some("MUSIC_PAGE_TYPE_ALBUM") => Kind::Album,
        _ => match runs(subtitle).first().map(|run| &run["text"]) {
            Some(first) if first == "Song" => Kind::Song,
            Some(_) => Kind::Video,
            None => kind_by_id(&id),
        },
    };
    let mut artists = linked(subtitle, "UC");
    match kind {
        Kind::Album | Kind::Song => {}
        Kind::Video => artists.truncate(1),
        _ => artists.clear(),
    }
    Some(Item {
        kind,
        id,
        title: text(&tile["title"]),
        subtitle: text(subtitle),
        artists,
        album: None,
        thumbnail: artwork(tile),
        wide: is_wide(tile),
        duration_sec: None,
        // Version 2 marked only rows, never tiles.
        explicit: false,
    })
}

/// "Remove from playlist" is only in the menu when the account can edit the playlist.
fn removal(menu: &Value) -> Option<Removal> {
    let edit = find(menu, "playlistEditEndpoint");
    let action = list(&edit["actions"])
        .iter()
        .find(|action| action["action"] == "ACTION_REMOVE_VIDEO")?;
    Some(Removal {
        playlist_id: string(&edit["playlistId"])?,
        set_video_id: string(&action["setVideoId"])?,
    })
}

/// The token behind "Remove from history". Another entry's would change something else.
fn history_token(menu: &Value) -> Option<String> {
    fn look(node: &Value, in_history: bool) -> Option<String> {
        match node {
            Value::Array(nodes) => nodes.iter().find_map(|n| look(n, in_history)),
            Value::Object(entries) => {
                let label = raw_text(&node["text"]).to_lowercase();
                let here = in_history || label.contains("history");
                let token = string(&node["feedbackToken"]).filter(|_| here);
                token.or_else(|| entries.values().find_map(|n| look(n, here)))
            }
            _ => None,
        }
    }
    look(menu, false)
}

pub fn carousel_shelf(node: &Value) -> Option<Shelf> {
    let header = &node["header"]["musicCarouselShelfBasicHeaderRenderer"];
    let first = &node["contents"][0];
    let from_list = first.get("musicResponsiveListItemRenderer").is_some();
    let more = &header["moreContentButton"]["buttonRenderer"]["navigationEndpoint"];
    Some(Shelf {
        strapline: filled(text(&header["strapline"])),
        ..shelf(&header["title"], &node["contents"], from_list, link(more))?
    })
}

pub fn list_shelf(node: &Value) -> Option<Shelf> {
    shelf(&node["title"], &node["contents"], true, see_all(node))
}

pub fn see_all(shelf: &Value) -> Option<Link> {
    link(&shelf["bottomEndpoint"])
        .or_else(|| link(&shelf["bottomButton"]["buttonRenderer"]["navigationEndpoint"]))
}

/// A shelf without a title or without items isn't shown.
fn shelf(title: &Value, nodes: &Value, from_list: bool, see_all: Option<Link>) -> Option<Shelf> {
    let items = items(nodes);
    let first = items.first()?;
    let wide = items.iter().filter(|item| item.wide).count();
    let layout = if from_list && matches!(first.kind, Kind::Song | Kind::Video) {
        Layout::Tracks
    } else if items.iter().all(|item| item.kind == Kind::Artist) {
        Layout::Circle
    } else if wide * 2 > items.len() {
        Layout::Video
    } else {
        Layout::Square
    };
    Some(Shelf {
        title: filled(text(title))?,
        strapline: None,
        layout,
        items,
        see_all,
    })
}
