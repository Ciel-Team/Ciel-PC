//! Reads whole pages.

use serde_json::Value;
use url::Url;

use super::{
    items::{
        carousel_shelf, item, items, kind_by_id, linked, list_shelf, see_all, tracks, video_type,
    },
    read::{
        artwork, continuation, filled, find, find_all, is_explicit, link, list, raw_text, runs,
        seconds, string, text,
    },
};
use crate::model::{
    ArtistPage, BrowsePage, Candidate, Category, CategoryGroup, Completion, Item, Kind, ListPage,
    Named, Radio, Saved, SearchResults, Shelf, Suggestions, Track,
};

const LIST: &str = "musicShelfRenderer";
const PLAYLIST: &str = "musicPlaylistShelfRenderer";

/// The shelves of Home or Explore, or of the next part of Home.
pub fn shelves(reply: &Value) -> Vec<Shelf> {
    let found = find_all(reply, "musicCarouselShelfRenderer");
    found.into_iter().filter_map(carousel_shelf).collect()
}

/// What asks for the next part of Home.
pub fn next_shelves(reply: &Value) -> Option<String> {
    let sections = both(reply, "sectionListRenderer", "sectionListContinuation");
    sections.into_iter().find_map(continuation)
}

pub fn album(id: &str, reply: &Value) -> ListPage {
    let url = find(&reply["microformat"], "urlCanonical").as_str();
    let url = url.and_then(|url| Url::parse(url).ok());
    ListPage {
        tracks: tracks(&find(&reply["contents"], LIST)["contents"]),
        playlist_id: url.and_then(|url| query(&url, "list")),
        more: shelves(&reply["contents"]),
        ..header(id, reply)
    }
}

pub fn playlist(id: &str, reply: &Value) -> ListPage {
    ListPage {
        tracks: tracks(&find(&reply["contents"], PLAYLIST)["contents"]),
        ..header(id, reply)
    }
}

/// The next part of a playlist, and what asks for the one after.
pub fn more_tracks(reply: &Value) -> (Vec<Track>, Option<String>) {
    let later = find(reply, "appendContinuationItemsAction");
    let list = match later {
        Value::Null => both(reply, PLAYLIST, "musicPlaylistShelfContinuation")
            .first()
            .copied()
            .unwrap_or(&Value::Null),
        later => later,
    };
    let nodes = list.get("contents").unwrap_or(&list["continuationItems"]);
    (tracks(nodes), continuation(list))
}

fn query(url: &Url, name: &str) -> Option<String> {
    let mut pairs = url.query_pairs();
    let found = pairs.find(|(key, _)| key == name)?;
    Some(found.1.into_owned())
}

fn header(id: &str, reply: &Value) -> ListPage {
    let header = find(&reply["contents"], "musicResponsiveHeaderRenderer");
    let about = &header["description"]["musicDescriptionShelfRenderer"]["description"];
    let artists = runs(&header["straplineTextOne"]).iter().filter_map(|run| {
        let name = run["text"].as_str()?.trim();
        (!matches!(name, "" | "•" | "," | "&")).then(|| Named {
            name: name.to_owned(),
            id: link(&run["navigationEndpoint"]).map(|link| link.browse_id),
        })
    });
    ListPage {
        id: id.to_owned(),
        title: text(&header["title"]),
        subtitle: text(&header["subtitle"]),
        meta: text(&header["secondSubtitle"]),
        description: description(about),
        thumbnail: artwork(header),
        artists: artists.collect(),
        explicit: is_explicit(&header["subtitleBadge"]),
        library: list(&header["buttons"]).iter().find_map(saved),
        tracks: Vec::new(),
        playlist_id: None,
        more: Vec::new(),
    }
}

/// The "Add to Library" button, which works by liking the list.
fn saved(button: &Value) -> Option<Saved> {
    let button = button.get("toggleButtonRenderer")?;
    Some(Saved {
        playlist_id: string(&find(button, "target")["playlistId"])?,
        saved: button["isToggled"] == true,
    })
}

/// YouTube shortens long addresses in descriptions; this puts the full ones back.
fn description(node: &Value) -> Option<String> {
    let pieces = runs(node).iter().map(|run| {
        let shown = run["text"].as_str().unwrap_or_default();
        let start = shown.trim().to_lowercase();
        let is_address = ["http://", "https://", "www."]
            .iter()
            .any(|prefix| start.starts_with(prefix));
        match run["navigationEndpoint"]["urlEndpoint"]["url"].as_str() {
            Some(url) if is_address && url.starts_with("http") => direct(url),
            _ => shown.to_owned(),
        }
    });
    filled(pieces.collect::<String>().trim().to_owned())
}

/// Where one of YouTube's redirect addresses really goes.
fn direct(address: &str) -> String {
    let target = Url::parse(address).ok().and_then(|url| {
        let host = url.host_str().unwrap_or_default();
        let ours = host == "youtube.com" || host.ends_with(".youtube.com");
        (ours && url.path() == "/redirect").then(|| query(&url, "q"))?
    });
    target
        .filter(|to| to.starts_with("http://") || to.starts_with("https://"))
        .unwrap_or_else(|| address.to_owned())
}

pub fn artist(id: &str, reply: &Value) -> ArtistPage {
    let header = ["musicImmersiveHeaderRenderer", "musicVisualHeaderRenderer"]
        .iter()
        .find_map(|key| reply["header"].get(key))
        .unwrap_or(&Value::Null);
    let top = find(&reply["contents"], LIST);
    ArtistPage {
        id: id.to_owned(),
        name: text(&header["title"]),
        description: description(&header["description"]),
        hero_image: artwork(header),
        top_songs: tracks(&top["contents"]),
        top_songs_see_all: see_all(top),
        shelves: shelves(&reply["contents"]),
    }
}

/// YouTube sends the best match, then every kind mixed together. This groups them by kind.
pub fn search(reply: &Value) -> SearchResults {
    let mut results = SearchResults::default();
    let sections = find(&reply["contents"], "sectionListRenderer");
    for section in list(&sections["contents"]) {
        if let Some(card) = section.get("musicCardShelfRenderer") {
            let best = best_match(card);
            results.top.extend(best.clone());
            let others = items(&card["contents"]);
            best.into_iter()
                .chain(others)
                .for_each(|found| sort_in(&mut results, found));
        }
        for key in ["itemSectionRenderer", LIST] {
            for found in items(&section[key]["contents"]) {
                sort_in(&mut results, found);
            }
        }
    }
    let firsts = [
        &results.songs,
        &results.albums,
        &results.artists,
        &results.playlists,
    ];
    for group in firsts {
        let is_new = |found: &&Item| results.top.iter().all(|top| top.id != found.id);
        if let Some(first) = group.iter().find(is_new)
            && results.top.len() < 6
        {
            results.top.push(first.clone());
        }
    }
    results
}

fn sort_in(results: &mut SearchResults, found: Item) {
    let group = match found.kind {
        Kind::Song => &mut results.songs,
        Kind::Artist => &mut results.artists,
        Kind::Album => &mut results.albums,
        Kind::Playlist => &mut results.playlists,
        Kind::Video => &mut results.videos,
        _ => return,
    };
    if group.iter().all(|known| known.id != found.id) {
        group.push(found);
    }
}

fn best_match(card: &Value) -> Option<Item> {
    let video = string(&card["onTap"]["watchEndpoint"]["videoId"]);
    let is_video = video.is_some();
    let id = link(&card["onTap"]).map(|link| link.browse_id).or(video)?;
    let subtitle = text(&card["subtitle"]);
    let start = subtitle.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|word| start.starts_with(word));
    let kind = if says(&["artist"]) {
        Kind::Artist
    } else if says(&["album", "single", "ep"]) {
        Kind::Album
    } else if says(&["playlist"]) {
        Kind::Playlist
    } else if is_video && says(&["video"]) {
        Kind::Video
    } else if is_video {
        Kind::Song
    } else {
        kind_by_id(&id)
    };
    Some(Item {
        kind,
        id,
        title: text(&card["title"]),
        subtitle,
        artists: Vec::new(),
        album: None,
        thumbnail: artwork(card),
        wide: false,
        duration_sec: None,
        explicit: is_explicit(&card["subtitleBadges"]),
    })
}

/// The rows of a search for songs or videos only.
pub fn found_tracks(reply: &Value) -> Vec<Track> {
    tracks(&find(&reply["contents"], LIST)["contents"])
}

/// The rows of a search for any one kind.
pub fn found_items(reply: &Value) -> Vec<Item> {
    items(&find(&reply["contents"], LIST)["contents"])
}

pub fn suggestions(reply: &Value) -> Suggestions {
    let mut out = Suggestions::default();
    let sections = find_all(&reply["contents"], "searchSuggestionsSectionRenderer");
    for node in sections.iter().flat_map(|s| list(&s["contents"])) {
        let Some(query) = node.get("searchSuggestionRenderer") else {
            out.items.extend(item(node));
            continue;
        };
        let suggestion = &query["suggestion"];
        // YouTube sets what was typed in bold.
        let part = |typed: bool| {
            let runs = runs(suggestion).iter();
            runs.filter(|run| (run["bold"] == true) == typed)
                .filter_map(|run| run["text"].as_str())
                .collect()
        };
        out.queries.push(Completion {
            text: raw_text(suggestion),
            typed: part(true),
            rest: part(false),
        });
    }
    out
}

pub fn categories(reply: &Value) -> Vec<CategoryGroup> {
    let grids = find_all(reply, "gridRenderer").into_iter();
    let groups = grids.map(|grid| CategoryGroup {
        title: raw_text(&grid["header"]["gridHeaderRenderer"]["title"]),
        categories: list(&grid["items"]).iter().filter_map(category).collect(),
    });
    groups
        .filter(|group| !group.categories.is_empty())
        .collect()
}

fn category(node: &Value) -> Option<Category> {
    let button = node.get("musicNavigationButtonRenderer")?;
    let stripe = button["solid"]["leftStripeColor"].as_u64();
    let [_, red, green, blue] = (stripe.unwrap_or(0xff44_4444) as u32).to_be_bytes();
    Some(Category {
        title: raw_text(&button["buttonText"]),
        color: format!("rgb({red}, {green}, {blue})"),
        link: link(&button["clickCommand"])?,
    })
}

/// A See All page, a mood, a genre or a part of the library, or the next part of one.
pub fn browse(reply: &Value) -> BrowsePage {
    let lists = both(reply, LIST, "musicShelfContinuation");
    let playlists = both(reply, PLAYLIST, "musicPlaylistShelfContinuation");
    let grids = both(reply, "gridRenderer", "gridContinuation");
    let mut page = BrowsePage {
        title: text(&reply["header"]["musicHeaderRenderer"]["title"]),
        shelves: shelves(reply),
        grid: grids.iter().flat_map(|g| items(&g["items"])).collect(),
        tracks: Vec::new(),
    };
    page.shelves
        .extend(lists.iter().copied().filter_map(list_shelf));
    for list in lists.iter().chain(&playlists) {
        page.tracks.extend(tracks(&list["contents"]));
        // The library lists artists and albums as rows.
        let others = items(&list["contents"]).into_iter();
        page.grid
            .extend(others.filter(|i| !matches!(i.kind, Kind::Song | Kind::Video)));
    }
    page
}

/// What asks for the next part. A page of several lists, such as History, has none.
pub fn next_browse(reply: &Value) -> Option<String> {
    if let Some(grid) = both(reply, "gridRenderer", "gridContinuation").first() {
        return continuation(grid);
    }
    let mut lists = both(reply, LIST, "musicShelfContinuation");
    lists.extend(both(reply, PLAYLIST, "musicPlaylistShelfContinuation"));
    match lists[..] {
        [only] => continuation(only),
        _ => None,
    }
}

/// A page's first part and its later parts keep the same thing under two names.
fn both<'a>(reply: &'a Value, first: &str, later: &str) -> Vec<&'a Value> {
    let mut found = find_all(reply, first);
    found.extend(find_all(reply, later));
    found
}

/// The songs YouTube Music would play after `seed`.
pub fn radio(seed: &str, reply: &Value) -> Radio {
    let rows = list(&find(&reply["contents"], "playlistPanelRenderer")["contents"]);
    let mut cuts = rows.iter().flat_map(cuts);
    let seed_is_video = cuts
        .find(|cut| cut["videoId"] == seed)
        .is_some_and(is_music_video);
    let candidates = rows.iter().filter_map(|row| candidate(row, seed_is_video));
    Radio {
        candidates: candidates.collect(),
        seed_is_video,
    }
}

/// A row's versions: most pair the song with its music video.
fn cuts(row: &Value) -> Vec<&Value> {
    let pair = &row["playlistPanelVideoWrapperRenderer"];
    let others = list(&pair["counterpart"]).iter();
    [row, &pair["primaryRenderer"]]
        .into_iter()
        .chain(others.map(|other| &other["counterpartRenderer"]))
        .filter_map(|holder| holder.get("playlistPanelVideoRenderer"))
        .collect()
}

fn is_music_video(cut: &Value) -> bool {
    match video_type(&cut["navigationEndpoint"]) {
        Some(kind) => kind != "MUSIC_VIDEO_TYPE_ATV",
        None => linked(&cut["longBylineText"], "MPR").is_empty(),
    }
}

fn candidate(row: &Value, want_video: bool) -> Option<Candidate> {
    let cuts = cuts(row);
    let wanted = cuts.iter().find(|cut| is_music_video(cut) == want_video);
    let cut = wanted.or(cuts.first())?;
    Some(Candidate {
        track: Track {
            video_id: string(&cut["videoId"])?,
            title: raw_text(&cut["title"]),
            artists: linked(&cut["longBylineText"], "UC"),
            album: linked(&cut["longBylineText"], "MPR").into_iter().next(),
            duration_sec: seconds(&text(&cut["lengthText"])),
            explicit: is_explicit(&cut["badges"]),
            thumbnail: artwork(cut),
            ..Default::default()
        },
        is_video: is_music_video(cut),
    })
}
