//! Home shelves made from someone's own listening rather than YouTube's generic feed.
//! The last songs played, this week's favourites and the all-time top seed radios, and
//! those radios vote for what comes next.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Local};

use crate::{
    matching::Title,
    model::{Item, Layout, Shelf, Track},
    replay::{Period, Session, summarize},
};

const DAY: i64 = 24 * 60 * 60 * 1000;
/// A shelf with fewer songs than this is left out.
const FEWEST: usize = 5;
const SHELF: usize = 15;
/// Radios are fetched afresh each time, so only this many seeds ask for one.
const SEEDS: usize = 10;
/// How many of the radios get a shelf on Home. The rest go to Explore.
const ON_HOME: usize = 2;

struct Heard {
    track: Track,
    plays: u32,
    last: i64,
}

/// What the history says, most listened first.
pub struct Listening {
    all: Vec<Heard>,
    week: Vec<Track>,
    /// This month's most played artists.
    artists: Vec<String>,
}

impl Listening {
    pub fn read(sessions: &[Session], now: DateTime<Local>) -> Self {
        let mut counted: HashMap<&str, (u32, i64)> = HashMap::new();
        for session in sessions {
            let heard = counted.entry(&session.video_id).or_default();
            heard.0 += u32::from(session.counted);
            heard.1 = heard.1.max(session.started_at);
        }
        let songs = |period| summarize(sessions, period, now).songs.into_iter();
        let all = songs(Period::All).map(|row| {
            let (plays, last) = counted[row.track.video_id.as_str()];
            Heard {
                track: row.track.track(),
                plays,
                last,
            }
        });
        let month = summarize(sessions, Period::Month, now);
        Self {
            all: all.collect(),
            week: songs(Period::Week).map(|row| row.track.track()).collect(),
            artists: month
                .artists
                .into_iter()
                .take(10)
                .map(|a| a.title)
                .collect(),
        }
    }

    /// The songs whose radios the shelves are made from. `account` is what the signed-in
    /// account played lately and `picks` a song of each artist chosen at the start.
    pub fn seeds(&self, account: &[Track], picks: &[Track]) -> Vec<Track> {
        let mut recent: Vec<&Heard> = self.all.iter().collect();
        recent.sort_by_key(|heard| -heard.last);
        let played = (self.week.iter().take(5))
            .chain(recent.iter().take(5).map(|heard| &heard.track))
            .chain(self.all.iter().take(10).map(|heard| &heard.track));
        let mut artists = HashSet::new();
        // The account's share shrinks as this app's own history grows.
        let share = 8usize.saturating_sub(self.all.len() / 10).max(3);
        let account = account
            .iter()
            .filter(|track| artists.insert(lead(track).to_lowercase()))
            .take(share);
        let picked = match self.all.len() < 5 {
            true => picks.len(),
            false => 4,
        };
        let mut seen = HashSet::new();
        played
            .chain(account)
            .chain(picks.iter().take(picked))
            .filter(|track| seen.insert(track.video_id.as_str()))
            .take(SEEDS)
            .cloned()
            .collect()
    }
}

/// Home's shelves, and the ones left for Explore.
#[derive(Clone, Default)]
pub struct Feed {
    pub home: Vec<Shelf>,
    pub explore: Vec<Shelf>,
}

/// The first credited artist.
fn lead(track: &Track) -> &str {
    let name = track.artists.first().map_or("", |a| a.name.as_str());
    name.split([',', '&']).next().unwrap_or(name).trim()
}

/// The same for every upload of one recording.
fn key(track: &Track) -> String {
    let artist = lead(track);
    let read = Title::read(&track.title, artist);
    let takes: Vec<&str> = read.takes.iter().map(String::as_str).collect();
    format!(
        "{}|{}|{}",
        artist.to_lowercase(),
        read.core,
        takes.join(",")
    )
}

/// "Song (feat. X)" and "Song - From Film" become "Song".
fn short(title: &str) -> &str {
    let end = [" (", " [", " - "]
        .iter()
        .filter_map(|m| title.find(m))
        .min();
    match title[..end.unwrap_or(title.len())].trim() {
        "" => title,
        short => short,
    }
}

/// Songs by how many radios carry them, then by their best place in any.
fn by_votes(radios: &[(Track, Vec<Track>)], skip: &HashSet<&str>) -> Vec<Track> {
    let mut found: Vec<(Track, usize, usize)> = Vec::new();
    let mut at: HashMap<&str, usize> = HashMap::new();
    for (_, radio) in radios {
        let mut once = HashSet::new();
        let songs = radio
            .iter()
            .filter(|t| !skip.contains(t.video_id.as_str()) && once.insert(&t.video_id));
        for (place, song) in songs.enumerate() {
            let index = *at.entry(&song.video_id).or_insert(found.len());
            if index == found.len() {
                found.push((song.clone(), 0, place));
            }
            found[index].1 += 1;
            found[index].2 = found[index].2.min(place);
        }
    }
    found.sort_by_key(|(_, votes, best)| (std::cmp::Reverse(*votes), *best));
    found.into_iter().map(|(track, ..)| track).collect()
}

/// Up to `limit` songs not used yet, each recording once. They count as used.
fn take<'a>(
    from: impl IntoIterator<Item = &'a Track>,
    used: &mut HashSet<String>,
    limit: usize,
) -> Vec<Track> {
    let mut taken = Vec::new();
    for track in from {
        if taken.len() < limit && used.insert(key(track)) {
            taken.push(track.clone());
        }
    }
    taken
}

/// Radio shelves take turns being named after the song and after its artist.
#[derive(Default)]
struct Titles {
    turn: usize,
    named: HashSet<String>,
}

impl Titles {
    fn next(&mut self, seed: &Track) -> String {
        let artist = lead(seed);
        let turn = self.turn % 4;
        self.turn += 1;
        if turn == 0 || artist.is_empty() || !self.named.insert(artist.to_lowercase()) {
            return format!("More like {}", short(&seed.title));
        }
        match turn {
            1 => format!("Similar to {artist}"),
            2 => format!("{artist} radio"),
            _ => format!("{artist} and artists like them"),
        }
    }
}

fn shelf(title: impl Into<String>, songs: &[Track], layout: Layout) -> Option<Shelf> {
    (songs.len() >= FEWEST).then(|| Shelf {
        title: title.into(),
        strapline: None,
        layout,
        items: songs.iter().map(Item::song).collect(),
        see_all: None,
    })
}

/// `radios` pairs each seed with what its radio plays. `familiar` names the artists
/// chosen at the start.
pub fn build(
    listening: &Listening,
    familiar: &[String],
    radios: &[(Track, Vec<Track>)],
    now: i64,
) -> Feed {
    let seeds: HashSet<&str> = radios.iter().map(|(s, _)| s.video_id.as_str()).collect();
    let ranked = by_votes(radios, &seeds);
    let lasts: HashMap<&str, i64> = (listening.all.iter())
        .map(|h| (h.track.video_id.as_str(), h.last))
        .collect();
    let heard: HashSet<String> = listening.all.iter().map(|h| key(&h.track)).collect();
    let known: HashSet<String> = (listening.artists.iter().chain(familiar))
        .map(|name| name.to_lowercase())
        .collect();
    let knows = |track: &Track| known.contains(&lead(track).to_lowercase());
    let mut used = HashSet::new();
    let mut titles = Titles::default();

    let rested = ranked
        .iter()
        .filter(|t| now - lasts.get(t.video_id.as_str()).copied().unwrap_or(0) > DAY);
    let quick = take(rested, &mut used, 20);
    let mut home: Vec<Shelf> = shelf("Quick picks", &quick, Layout::Tracks)
        .into_iter()
        .collect();
    for (seed, radio) in radios.iter().take(ON_HOME) {
        let fresh = radio
            .iter()
            .filter(|t| !seeds.contains(t.video_id.as_str()));
        let songs = take(fresh, &mut used, SHELF);
        if songs.len() >= FEWEST {
            home.extend(shelf(titles.next(seed), &songs, Layout::Square));
        }
    }
    let favoured = ranked.iter().filter(|t| knows(t));
    let mix = take(favoured.chain(&ranked), &mut used, SHELF);
    home.extend(shelf("Your mix", &mix, Layout::Square));
    let unheard = ranked
        .iter()
        .filter(|t| !knows(t) && !heard.contains(&key(t)));
    let discover = take(unheard, &mut used, 10);
    home.extend(shelf("Discover", &discover, Layout::Square));
    let forgotten: Vec<Track> = (listening.all.iter())
        .filter(|h| h.plays >= 3 && h.last > 0 && h.last < now - 30 * DAY)
        .take(SHELF)
        .map(|h| h.track.clone())
        .collect();
    home.extend(shelf("Forgotten favorites", &forgotten, Layout::Square));

    // Explore only avoids repeating itself: with few seeds Home would use every song.
    let mut used = HashSet::new();
    let explore = radios.iter().skip(ON_HOME).filter_map(|(seed, radio)| {
        let fresh = radio
            .iter()
            .filter(|t| !seeds.contains(t.video_id.as_str()));
        let songs = take(fresh, &mut used, SHELF);
        (songs.len() >= FEWEST)
            .then(|| titles.next(seed))
            .and_then(|title| shelf(title, &songs, Layout::Square))
    });
    Feed {
        home,
        explore: explore.collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn songs(names: &[&str]) -> Vec<Track> {
        let one = |name: &&str| Track::named(name, &format!("{name} song"), name);
        names.iter().map(one).collect()
    }

    #[test]
    fn a_song_in_more_radios_comes_first() {
        let seed = Track::named("seed", "Seed", "S");
        let radios = vec![
            (seed.clone(), songs(&["one", "two"])),
            (seed, songs(&["three", "two"])),
        ];
        let ids: Vec<String> = by_votes(&radios, &HashSet::new())
            .into_iter()
            .map(|t| t.video_id)
            .collect();
        assert_eq!(ids, ["two", "one", "three"]);
    }

    #[test]
    fn no_song_is_on_two_of_homes_shelves() {
        let radio = songs(&["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"]);
        let radios = vec![(Track::named("seed", "Seed - Live", "S"), radio)];
        let listening = Listening::read(&[], Local::now());
        let feed = build(&listening, &[], &radios, 10 * DAY);
        let ids: Vec<&String> = feed
            .home
            .iter()
            .flat_map(|s| &s.items)
            .map(|i| &i.id)
            .collect();
        let once: HashSet<&&String> = ids.iter().collect();
        assert_eq!(ids.len(), once.len());
        assert_eq!(feed.home[0].title, "Quick picks");
    }

    #[test]
    fn a_title_is_shortened() {
        assert_eq!(short("Halo (feat. X) [Remastered]"), "Halo");
        assert_eq!(short("(Intro)"), "(Intro)");
    }
}
