//! What each Replay story page says and plays, with version 2's wording.

use std::collections::HashSet;

use chrono::{Local, TimeZone};
use ciel_core::replay::{Row, Session, Summary, thousands};

use super::listening;

pub type StoryPage = &'static str;

pub const ALL: [&str; 7] = [
    "intro", "minutes", "artists", "songs", "albums", "habits", "summary",
];

/// The pages this summary has: no albums page without an album.
pub fn pages(summary: &Summary) -> Vec<&'static str> {
    ALL.into_iter()
        .filter(|page| *page != "albums" || !summary.albums.is_empty())
        .collect()
}

/// Hue rotation for each page's background, in degrees.
pub fn hue(page: &str) -> f32 {
    match page {
        "minutes" => 40.0,
        "songs" => 95.0,
        "artists" => 145.0,
        "albums" => 195.0,
        "habits" => 285.0,
        "summary" => 325.0,
        _ => 0.0,
    }
}

fn count(n: usize, noun: &str) -> String {
    let s = if n == 1 { "" } else { "s" };
    format!("{} {noun}{s}", thousands(n as u64))
}

fn minutes(ms: u64) -> usize {
    (ms / 60_000) as usize
}

/// The heading in three parts; the middle one is highlighted.
pub fn headline(s: &Summary, page: &str, label: &str, week: bool) -> [String; 3] {
    let three = |a: &str, b: String, c: String| [a.to_owned(), b, c];
    match page {
        "intro" => three("Your ", "Wrapped".into(), " is here.".into()),
        "minutes" => three(
            "You spent ",
            count(minutes(s.total_ms), "minute"),
            " listening.".into(),
        ),
        "songs" => three(
            "All told, ",
            count(s.plays as usize, "play"),
            " made up your listening.".into(),
        ),
        "artists" => three(
            "The ",
            "artist".into(),
            " who kept pulling you back.".into(),
        ),
        "albums" => three("Lately, ", "The album".into(), " had your ear.".into()),
        "habits" => three(
            "You found ",
            count(s.songs.len(), "song"),
            format!(" from {}.", count(s.artists.len(), "artist")),
        ),
        _ => three(
            "Your ",
            if week {
                "week".into()
            } else {
                label.to_owned()
            },
            " in music.".into(),
        ),
    }
}

pub fn hour(hour: u32) -> String {
    match hour {
        0 => "Midnight".into(),
        12 => "Midday".into(),
        _ => format!("{} {}", hour % 12, if hour < 12 { "AM" } else { "PM" }),
    }
}

/// The line under the collage of the first two pages.
pub fn note(s: &Summary, page: &str) -> String {
    if page == "intro" {
        return "Made on this device from your own history. Nothing leaves it.".into();
    }
    let hours = s.total_ms / 3_600_000;
    let start = match hours {
        0 => "Across ".to_owned(),
        _ => format!("{} hours, ", thousands(hours)),
    };
    let when = s
        .peak_hour
        .map(|h| format!(", mostly around {}", hour(h)))
        .unwrap_or_default();
    format!("{start}{}{when}.", count(s.plays as usize, "play"))
}

/// The pictures of the collage: up to three covers, then up to three faces (`true`).
pub fn collage(s: &Summary) -> Vec<(String, bool)> {
    let mut seen = HashSet::new();
    let mut pick = |rows: &[Row], round: bool| -> Vec<(String, bool)> {
        rows.iter()
            .filter_map(|row| row.artwork.clone())
            .filter(|art| seen.insert(art.clone()))
            .take(3)
            .map(|art| (art, round))
            .collect()
    };
    let mut art = pick(&s.songs, false);
    art.extend(pick(&s.artists, true));
    art
}

pub fn art_of(s: &Summary, page: &str) -> Option<String> {
    let pinned = match page {
        "songs" => s.songs.first(),
        "artists" => s.artists.first(),
        "albums" => s.albums.first(),
        _ => None,
    };
    if let Some(art) = pinned.and_then(|row| row.artwork.clone()) {
        return Some(art);
    }
    let mut pool: Vec<&String> = Vec::new();
    for row in s.songs.iter().chain(&s.artists).chain(&s.albums) {
        if let Some(art) = row.artwork.as_ref().filter(|art| !pool.contains(art)) {
            pool.push(art);
        }
    }
    let order = [
        "intro", "minutes", "artists", "songs", "albums", "genres", "habits", "summary",
    ];
    let at = order.iter().position(|p| *p == page).unwrap_or(0);
    (!pool.is_empty()).then(|| pool[at % pool.len()].clone())
}

/// The habits page: albums, the busiest day and the peak hour.
pub fn habits(s: &Summary) -> Vec<(String, String)> {
    let mut facts = Vec::new();
    if !s.albums.is_empty() {
        facts.push((
            thousands(s.albums.len() as u64),
            "Different albums".to_owned(),
        ));
    }
    if let Some(day) = s
        .busiest_day
        .and_then(|ms| Local.timestamp_millis_opt(ms).single())
    {
        let busy = format!("Busiest day: {}", listening(s.busiest_day_ms));
        facts.push((day.format("%B %-d").to_string(), busy));
    }
    if let Some(peak) = s.peak_hour {
        facts.push((hour(peak), "Your listening hours".to_owned()));
    }
    facts
}

/// The summary page's two columns.
pub fn recap(s: &Summary) -> Vec<(String, String)> {
    let first = |rows: &[Row]| rows.first().map(|row| row.title.clone());
    [
        ("Minutes", Some(thousands(s.total_ms / 60_000))),
        ("Top song", first(&s.songs)),
        ("Top artist", first(&s.artists)),
        ("Top album", first(&s.albums)),
    ]
    .into_iter()
    .filter_map(|(label, value)| Some((label.to_owned(), value?)))
    .collect()
}

/// The song clip for each page: top song, top artist's, an album's, then others not yet
/// played.
pub fn clip<'a>(s: &'a Summary, page: &str) -> Option<&'a Session> {
    let songs: Vec<&Session> = s.songs.iter().map(|row| &row.track).collect();
    let top = songs.first().copied();
    let mut used: HashSet<&str> = top.iter().map(|song| song.video_id.as_str()).collect();
    let lower = |text: &str| text.trim().to_lowercase();
    let name = s.artists.first().map(|row| lower(&row.title));
    let theirs: Vec<&Session> = songs
        .iter()
        .copied()
        .filter(|song| {
            name.as_ref()
                .is_some_and(|name| lower(&song.artist) == *name)
        })
        .collect();
    let fresh = theirs
        .iter()
        .copied()
        .find(|song| !used.contains(song.video_id.as_str()));
    let artist = fresh.or(theirs.first().copied());
    used.extend(artist.map(|song| song.video_id.as_str()));
    let album_name = s.albums.first().map(|row| &row.title);
    let on_album = songs.iter().copied().find(|song| {
        let named = song.album.is_some() && song.album.as_ref() == album_name;
        named && !used.contains(song.video_id.as_str())
    });
    let album = on_album.or(s.albums.first().map(|row| &row.track));
    used.extend(album.map(|song| song.video_id.as_str()));
    let mut others = [None, None];
    for other in &mut others {
        let free = songs
            .iter()
            .copied()
            .find(|song| !used.contains(song.video_id.as_str()));
        *other = free.or(top);
        used.extend(other.map(|song| song.video_id.as_str()));
    }
    match page {
        "artists" => artist,
        "albums" => album,
        "minutes" => others[0],
        "habits" => others[1],
        _ => top,
    }
}
/// Where the clip starts: just before the page's reveal, timed like Android.
pub fn clip_start(duration: f64, page: &str) -> f64 {
    let best = match duration {
        d if d <= 0.0 => 45.0,
        d if d < 60.0 => 0.0,
        d => (d * 0.3).max(20.0).min(d - 30.0),
    };
    let reveal = match page {
        "intro" => 1.2,
        "artists" | "songs" => 3.0,
        _ => 1.6,
    };
    (best + 0.25 - reveal).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(title: &str, artist: &str, id: &str, album: Option<&str>) -> Row {
        let track = Session {
            video_id: id.into(),
            title: title.into(),
            artist: artist.into(),
            album: album.map(Into::into),
            ..Session::default()
        };
        Row {
            key: title.to_lowercase(),
            title: title.into(),
            subtitle: Some(artist.into()),
            artwork: Some(format!("art-{id}")),
            ms: 60_000,
            plays: 1,
            track,
        }
    }

    #[test]
    fn each_page_plays_a_different_song_where_it_can() {
        let summary = Summary {
            songs: vec![
                row("One", "A", "1", None),
                row("Two", "B", "2", Some("Disc")),
                row("Three", "A", "3", None),
                row("Four", "C", "4", None),
            ],
            artists: vec![row("A", "", "x", None)],
            albums: vec![row("Disc", "B", "2", Some("Disc"))],
            ..Summary::default()
        };
        let id = |page| clip(&summary, page).map(|s| s.video_id.as_str());
        assert_eq!(id("intro"), Some("1"));
        assert_eq!(id("artists"), Some("3"));
        assert_eq!(id("albums"), Some("2"));
        assert_eq!(id("minutes"), Some("4"));
        assert_eq!(id("habits"), Some("1"));
        assert_eq!(pages(&summary).len(), 7);
    }

    #[test]
    fn clips_start_before_the_reveal() {
        assert_eq!(clip_start(0.0, "intro"), 44.05);
        assert_eq!(clip_start(40.0, "songs"), 0.0);
        assert!((clip_start(200.0, "minutes") - 58.65).abs() < 1e-9);
        assert_eq!(
            headline(&Summary::default(), "minutes", "", false)[1],
            "0 minutes"
        );
    }
}
