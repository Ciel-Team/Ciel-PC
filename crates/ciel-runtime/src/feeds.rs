//! What Home and Explore show besides YouTube Music's own shelves. Every function
//! here asks servers, so call it off the window.

use std::{
    fs,
    sync::{Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

use anyhow::Result;
use ciel_core::{
    ai_music,
    choices::feed_countries,
    feed::{blend, genres, personal},
    model::{Item, Layout, Shelf, Track},
    replay::Period,
    youtube::{Library, YouTube},
};
use serde::{Deserialize, Serialize};

use crate::{online::Online, player::local::is_youtube, replay::Replay};

/// Songs on an add-on's row.
const ROW: usize = 15;
/// Building the history shelves asks YouTube some twenty things, so a build lasts.
const OWN_LASTS: Duration = Duration::from_secs(30 * 60);
/// How long after a chart round before another is tried.
const CHARTS_WAIT: Duration = Duration::from_secs(60 * 60);

/// A field of each artist chosen on the welcome screen.
fn chosen(online: &Online, field: &str) -> Vec<String> {
    let saved = online.store().settings.get("seedArtists").cloned();
    let artists = saved.iter().filter_map(|saved| saved.as_array()).flatten();
    artists
        .filter_map(|artist| artist[field].as_str().map(str::to_owned))
        .collect()
}

/// `ask` for each of `these` at once, keeping their order.
fn all_at_once<T: Send + Sync, R: Send>(
    these: &[T],
    ask: impl Fn(&T) -> Option<R> + Sync,
) -> Vec<R> {
    thread::scope(|scope| {
        let ask = &ask;
        let asked: Vec<_> = these
            .iter()
            .map(|one| scope.spawn(move || ask(one)))
            .collect();
        let answers = asked.into_iter().filter_map(|a| a.join().ok().flatten());
        answers.collect()
    })
}

/// Shelves from someone's own listening.
pub fn personal(online: &Online, replay: &Replay) -> Result<personal::Feed> {
    static KEPT: Mutex<Option<(Instant, personal::Feed)>> = Mutex::new(None);
    // Held while building, so Home and Explore never both build.
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, feed)) = kept.as_ref().filter(|(at, _)| at.elapsed() < OWN_LASTS) {
        return Ok(feed.clone());
    }
    let feed = build_personal(online, replay)?;
    if !feed.home.is_empty() {
        *kept = Some((Instant::now(), feed.clone()));
    }
    Ok(feed)
}

fn build_personal(online: &Online, replay: &Replay) -> Result<personal::Feed> {
    let youtube = online.youtube()?;
    let mut sessions = replay.sessions();
    sessions.retain(|session| is_youtube(&session.video_id));
    let listening = personal::Listening::read(&sessions, chrono::Local::now());
    let account = match online.cookies() {
        Some(_) => youtube
            .library(Library::Recent)
            .map(|part| part.data.tracks),
        None => Ok(Vec::new()),
    };
    let mut ids = chosen(online, "browseId");
    ids.truncate(8);
    // A chosen artist's best known song stands in for a played one.
    let picks = all_at_once(&ids, |id| {
        youtube.artist(id).ok()?.top_songs.into_iter().next()
    });
    let seeds = listening.seeds(&account.unwrap_or_default(), &picks);
    let radios = all_at_once(&seeds, |seed| {
        let radio = youtube.radio(&seed.video_id).ok()?;
        let songs: Vec<Track> = radio.candidates.into_iter().map(|c| c.track).collect();
        Some((seed.clone(), songs))
    });
    let familiar = chosen(online, "name");
    let now = ciel_core::unix_ms() as i64;
    Ok(personal::build(&listening, &familiar, &radios, now))
}

fn shelf(title: impl Into<String>, layout: Layout, items: Vec<Item>) -> Option<Shelf> {
    (!items.is_empty()).then(|| Shelf {
        title: title.into(),
        strapline: None,
        layout,
        items,
        see_all: None,
    })
}

/// The last charts found, kept in the profile.
#[derive(Default, Serialize, Deserialize)]
struct Charts {
    /// The day both were found whole.
    day: String,
    songs: Vec<Item>,
    albums: Vec<Item>,
}

fn find_charts(youtube: &YouTube, kept: &mut Charts, today: String) -> Result<()> {
    // The albums are not tried once the songs have been refused.
    let songs = youtube.chart_songs()?;
    let whole = !songs.is_empty();
    if whole {
        kept.songs = songs;
    }
    let albums = youtube.chart_albums()?;
    // An empty answer, as when offline, keeps the last chart and is asked again later.
    if !albums.is_empty() {
        kept.albums = albums;
        if whole {
            kept.day = today;
        }
    }
    Ok(())
}

/// Apple's worldwide charts, found on YouTube Music once a day. An older chart is shown
/// while today's can't be had.
pub fn charts(online: &Online) -> Result<Vec<Shelf>> {
    static TRIED: Mutex<Option<Instant>> = Mutex::new(None);
    let mut tried = TRIED.lock().unwrap_or_else(PoisonError::into_inner);
    let file = online.profile().join("charts.json");
    let read = fs::read(&file).ok();
    let mut kept: Charts = read
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let today = chrono::Local::now().date_naive().to_string();
    if kept.day != today && tried.is_none_or(|at| at.elapsed() >= CHARTS_WAIT) {
        *tried = Some(Instant::now());
        if let Err(problem) = find_charts(&online.youtube()?, &mut kept, today) {
            eprintln!("charts: {problem:#}");
        }
        let saved = serde_json::to_vec(&kept).map_err(std::io::Error::other);
        if let Err(problem) = saved.and_then(|bytes| fs::write(&file, bytes)) {
            eprintln!("charts: {problem}");
        }
    }
    let shelves = [
        shelf("Trending worldwide", Layout::Tracks, kept.songs),
        shelf("Top albums worldwide", Layout::Square, kept.albums),
    ];
    Ok(shelves.into_iter().flatten().collect())
}

/// Explore's shelves for Home. Its chart playlist is left out: Apple's chart replaces it.
pub fn supplement(online: &Online) -> Result<Vec<Shelf>> {
    let mut shelves = online.youtube()?.explore(&feed_countries())?.shelves;
    shelves.retain(|shelf| {
        let link = shelf.see_all.as_ref();
        !link.is_some_and(|link| link.browse_id.starts_with("VL"))
    });
    Ok(shelves)
}

fn hidden(track: &Track) -> bool {
    let names = track.artist_line();
    let album = track.album.as_ref().map_or("", |a| a.name.as_str());
    ai_music::hidden(
        &track.video_id,
        &track.title,
        &names,
        &track.artists,
        album,
        false,
    )
}

/// What every add-on finds for `words`, taking turns, or mixed up.
fn addon_row(online: &Online, words: &str, title: String, mix: bool) -> Option<Shelf> {
    let found = online.ask_addons(words).into_iter().filter_map(Result::ok);
    let found = found.map(|songs| {
        let fit = songs.into_iter().filter(|song| !hidden(song));
        fit.take(ROW * 2).collect()
    });
    let mut songs = blend::interleave(found.collect());
    if mix {
        fastrand::shuffle(&mut songs);
    }
    let items = songs.iter().take(ROW).map(Item::song).collect();
    shelf(title, Layout::Square, items)
}

fn has_addons(online: &Online) -> bool {
    online.addons().iter().any(|addon| addon.enabled)
}

/// Names a page's add-on rows, so they are fetched again when the add-ons change.
pub fn addon_key(online: &Online, page: &str) -> String {
    let addons = online.addons();
    let ids = addons.iter().filter(|a| a.enabled).map(|a| a.id.as_str());
    format!("addons {page} {}", ids.collect::<Vec<_>>().join(" "))
}

fn played_artists(replay: &Replay) -> Vec<String> {
    let artists = replay.summary(Period::All).artists;
    artists.into_iter().map(|row| row.title).collect()
}

/// Three artists' songs from the add-ons, mixed up, for Radio.
pub fn addon_radio(online: &Online, replay: &Replay) -> Vec<Shelf> {
    if !has_addons(online) {
        return Vec::new();
    }
    let mut artists = blend::taste_artists(&[chosen(online, "name"), played_artists(replay)]);
    artists.truncate(3);
    all_at_once(&artists, |artist| {
        addon_row(online, artist, format!("{artist} radio"), true)
    })
}

/// A row for each of six artists: ones chosen, ones played most and `recommended` ones.
pub fn addon_home(online: &Online, replay: &Replay, recommended: Vec<String>) -> Vec<Shelf> {
    if !has_addons(online) {
        return Vec::new();
    }
    let named = chosen(online, "name");
    let mut artists = blend::taste_artists(&[named, played_artists(replay), recommended]);
    artists.truncate(6);
    all_at_once(&artists, |artist| {
        let title = match blend::STARTERS.contains(&artist.as_str()) {
            true => artist.clone(),
            false => format!("More from {artist}"),
        };
        addon_row(online, artist, title, false)
    })
}

/// A row for each of the three genres heard most.
pub fn addon_explore(online: &Online, replay: &Replay) -> Vec<Shelf> {
    if !has_addons(online) {
        return Vec::new();
    }
    let played = replay.summary(Period::All).artists;
    let played: Vec<(String, u64)> = played.into_iter().map(|r| (r.title, r.ms)).collect();
    all_at_once(&genres::top(&played), |genre| {
        addon_row(online, genre, genre.clone(), false)
    })
}
