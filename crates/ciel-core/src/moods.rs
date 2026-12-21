//! Ciel's moods, as today: which seven to suggest now, and the playlists one plays from.

use std::collections::HashSet;

use anyhow::{Result, ensure};

mod places;

pub use self::places::is_summer;
use self::places::regional_words;
use crate::{
    model::{Item, Kind, Layout, Link, Shelf, Track},
    youtube::YouTube,
};

pub struct Mood {
    pub id: &'static str,
    pub title: &'static str,
    /// The YouTube Music mood page its songs come from.
    pub params: &'static str,
    /// Words in a shelf's title that suit it best.
    pub words: &'static [&'static str],
    pub background: u32,
    pub stroke: u32,
    /// The colour of the small line on its card.
    pub eyebrow: u32,
    /// How long one round of its drawing takes, in milliseconds.
    pub duration: u32,
}

macro_rules! moods {
    ($($id:literal $title:literal $params:literal [$($word:literal),*] $background:literal $stroke:literal $eyebrow:literal $duration:literal;)*) => {
        pub const MOODS: &[Mood] = &[$(Mood {
            id: $id, title: $title, params: $params, words: &[$($word),*], background: $background, stroke: $stroke,
            eyebrow: $eyebrow, duration: $duration,
        }),*];
    };
}

// From today's liveMoods.ts, which took them from Ciel's Android mood shelf.
moods! {
    "ENERGY" "Energy" "ggMPOg1uX2lRZUZiMnNrQnJW" [] 0x1EBD38 0xE2F6A2 0xE8FF9C 3000;
    "RELAX" "Relax" "ggMPOg1uX1JOQWZFeDByc2Jm" ["unwind", "peaceful", "relaxing", "laidback"] 0x31AFF3 0xB4E9FF 0xD6F3FF 5600;
    "FEELING_BLUE" "Blue" "ggMPOg1uX0JLQ0gySWZKZVY1" ["sad", "melanchol", "lonely"] 0x253AB2 0x6CC4FF 0xA9DBFF 3700;
    "FEEL_GOOD" "Feel good" "ggMPOg1uXzZQbDB5eThLRTQ3" [] 0xF2A900 0xFFE8A0 0xFFF27A 4000;
    "FOCUS" "Focus" "ggMPOg1uX0NvNGNhWThMYWRh" [] 0xF28400 0xFFD6A4 0xFFE2B8 3600;
    "HEARTBREAK" "Heartbreak" "ggMPOg1uX0JLQ0gySWZKZVY1" ["heartbreak", "breakup", "break-up", "broken", "heartache"] 0xEA3520 0xFFA690 0xFFC9BC 2700;
    "LOVE" "Love" "ggMPOg1uX0FzQ2FhZWtUY211" [] 0xF34CA0 0xFFB8DC 0xFFD0EA 1700;
    "AFTER_HOURS" "After hours" "ggMPOg1uX1JOQWZFeDByc2Jm" ["deep grooves", "electronic", "jazz", "r&b"] 0x3A1F78 0xC9B6FF 0xC9B6FF 4500;
    "ALONE_TIME" "Me time" "ggMPOg1uX1JOQWZFeDByc2Jm" ["mellow", "acoustic", "laidback"] 0x2C6E8C 0xA9E2F5 0xA9E2F5 4000;
    "CHILL" "Chill" "ggMPOg1uX1JOQWZFeDByc2Jm" ["chill", "chilled"] 0x138A86 0xA6F0E6 0xA6F0E6 5000;
    "COMMUTING" "On the way" "ggMPOg1uX044Z2o5WERLckpU" [] 0x17855F 0xA8EFD0 0xA8EFD0 2400;
    "EATING_COOKING" "Cooking and dinner" "ggMPOg1uX1JOQWZFeDByc2Jm" ["coffee", "soul", "jazz", "r&b"] 0xD9621A 0xFFD3A8 0xFFD3A8 3200;
    "EVENING" "Evening" "ggMPOg1uX1JOQWZFeDByc2Jm" ["unwind", "acoustic", "laidback", "jazz"] 0x2A3A8C 0xB8C6FF 0xB8C6FF 6000;
    "FITNESS" "Workout" "ggMPOg1uX09LWkhnTjRGRUJh" ["gym", "cardio", "essentials"] 0x8DB014 0xEFFFA8 0xEFFFA8 2000;
    "GAMING" "Gaming" "ggMPOg1uX3NmUVV4Vzl3WGQ0" [] 0x239A2A 0xB8FFB0 0xB8FFB0 6000;
    "HOME" "At home" "ggMPOg1uX1JOQWZFeDByc2Jm" ["coffee shop", "chill pop", "laidback"] 0x0E8A6C 0xA8F2DB 0xA8F2DB 4000;
    "MORNING" "Morning" "ggMPOg1uXzZQbDB5eThLRTQ3" ["happy", "confident", "pop"] 0xF08C1A 0xFFE2A6 0xFFE2A6 5000;
    "MOTIVATION" "Motivation" "ggMPOg1uX2lRZUZiMnNrQnJW" ["motivation", "power", "beast"] 0xC01E4A 0xFFB3C6 0xFFB3C6 1800;
    "OUTDOORS" "Outdoors" "ggMPOg1uX09LWkhnTjRGRUJh" ["outdoor", "running"] 0x4C8A1E 0xD4F5A8 0xD4F5A8 6000;
    "PARTY" "Party" "ggMPOg1uX0pmQ0s2V0JRclZs" [] 0xC2287A 0xFFC0E0 0xFFC0E0 3000;
    "SLEEP" "Sleep" "ggMPOg1uX1MxaFQ3Z0JMZkN4" [] 0x26266E 0xC2C6FF 0xC2C6FF 4500;
    "SOCIAL" "Get-together" "ggMPOg1uX0pmQ0s2V0JRclZs" ["party today", "chill party", "throwback"] 0xE0507A 0xFFD0DE 0xFFD0DE 3000;
    "SPORTS" "Sports" "ggMPOg1uX2lRZUZiMnNrQnJW" ["beast", "power", "hip-hop"] 0x1C6CD0 0xB8D8FF 0xB8D8FF 3000;
    "SUMMERTIME" "Summer" "ggMPOg1uXzZQbDB5eThLRTQ3" ["dance", "kicking back", "feel-good pop"] 0xFF8C00 0xFFE6A8 0xFFE6A8 8000;
    "HOLIDAY" "Holidays" "ggMPOg1uXzZQbDB5eThLRTQ3" ["throwback", "happy"] 0xC62828 0xFFC8C8 0xFFC8C8 8000;
    "WEEKEND" "Weekend" "ggMPOg1uX0pmQ0s2V0JRclZs" ["party today", "dance"] 0x7A3CC2 0xE2CCFF 0xE2CCFF 2400;
    "WELLBEING" "Wellbeing" "ggMPOg1uX1JOQWZFeDByc2Jm" ["mindfulness", "meditation", "yoga"] 0x36A98A 0xC6F7E6 0xC6F7E6 5000;
    "WORK" "Work" "ggMPOg1uX0NvNGNhWThMYWRh" ["flow", "instrumental", "reading"] 0x3E63C9 0xC4D2FF 0xC4D2FF 2000;
}

/// The activities a person can say they're doing, as today.
pub const ACTIVITIES: &[&str] = &[
    "Automatic",
    "Working",
    "Studying",
    "Working out",
    "Commuting",
    "Cooking",
    "Gaming",
    "Walking",
    "Relaxing",
    "Sleeping",
    "With friends",
];

/// The local time, as much of it as the moods need.
#[derive(Clone, Copy, Debug)]
pub struct When {
    pub year: i32,
    /// 1 to 12.
    pub month: u32,
    pub day: u32,
    /// 0 is Sunday.
    pub weekday: u32,
    pub hour: u32,
}

impl When {
    /// Days since 1 January 1970, as `Date.UTC` counts them.
    pub fn day_number(self) -> i64 {
        let (y, m) = (i64::from(self.year), i64::from(self.month));
        let y = if m <= 2 { y - 1 } else { y };
        let era = y.div_euclid(400);
        let year_of_era = y - era * 400;
        let day_of_year = (153 * ((m + 9) % 12) + 2) / 5 + i64::from(self.day) - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        era * 146_097 + day_of_era - 719_468
    }
}

pub fn mood(id: &str) -> Option<&'static Mood> {
    MOODS.iter().find(|mood| mood.id == id)
}

fn for_the_hour(hour: u32) -> &'static [&'static str] {
    match hour {
        5..=8 => &["MORNING", "ENERGY", "COMMUTING", "FITNESS", "WELLBEING"],
        9..=11 => &["FOCUS", "WORK", "MOTIVATION", "OUTDOORS", "FEEL_GOOD"],
        12..=16 => &[
            "FEEL_GOOD",
            "EATING_COOKING",
            "SPORTS",
            "SUMMERTIME",
            "HOLIDAY",
        ],
        17..=19 => &["EVENING", "COMMUTING", "HOME", "CHILL", "SOCIAL", "GAMING"],
        20..=22 => &["LOVE", "RELAX", "PARTY", "WEEKEND", "HEARTBREAK"],
        _ => &[
            "SLEEP",
            "AFTER_HOURS",
            "ALONE_TIME",
            "FEELING_BLUE",
            "RELAX",
        ],
    }
}

/// Words in an activity, and the moods they ask for first.
const FOR_THE_ACTIVITY: &[(&[&str], [&str; 3])] = &[
    (
        &[
            "workout",
            "working out",
            "fitness",
            "gym",
            "exercise",
            "running",
            "training",
            "cardio",
        ],
        ["FITNESS", "MOTIVATION", "ENERGY"],
    ),
    (
        &[
            "study", "studying", "focus", "reading", "work", "working", "coding", "office",
        ],
        ["FOCUS", "WORK", "WELLBEING"],
    ),
    (
        &[
            "commute",
            "commuting",
            "driving",
            "drive",
            "road trip",
            "on the way",
        ],
        ["COMMUTING", "ENERGY", "CHILL"],
    ),
    (
        &["cooking", "dinner", "breakfast", "lunch", "kitchen", "meal"],
        ["EATING_COOKING", "CHILL", "FEEL_GOOD"],
    ),
    (
        &["gaming", "games", "gameplay", "esports"],
        ["GAMING", "ENERGY", "FOCUS"],
    ),
    (
        &["sleep", "sleeping", "bedtime", "fall asleep"],
        ["SLEEP", "RELAX", "ALONE_TIME"],
    ),
    (
        &["walk", "walking", "hiking", "outdoors", "outside"],
        ["OUTDOORS", "WELLBEING", "CHILL"],
    ),
    (
        &["party", "friends", "social", "together", "dance"],
        ["SOCIAL", "PARTY", "ENERGY"],
    ),
    (
        &["relax", "relaxing", "yoga", "meditation", "unwind"],
        ["RELAX", "WELLBEING", "CHILL"],
    ),
];

/// Whether `word` stands on its own in `text`, as a regex's `\b` would find it.
fn has_word(text: &str, word: &str) -> bool {
    let text = text.to_lowercase();
    text.match_indices(word).any(|(at, _)| {
        let alone = |c: Option<char>| !c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        alone(text[..at].chars().next_back()) && alone(text[at + word.len()..].chars().next())
    })
}

/// Seven suggestions for now, in today's order: what the activity asks for, then the season,
/// then the hour's own moods, turning a little each hour.
pub fn suggested(now: When, activity: &str, countries: &[String]) -> Vec<&'static Mood> {
    let hour = now.hour;
    let turn = (now.day_number() + i64::from(hour)) as usize;
    let suited = for_the_hour(hour);
    let start = turn % suited.len();
    let asked = FOR_THE_ACTIVITY
        .iter()
        .find(|(words, _)| words.iter().any(|word| has_word(activity, word)))
        .map_or(&[][..], |(_, moods)| &moods[..]);
    let weekend = now.weekday == 0 || now.weekday == 6;
    let holiday = (now.month == 12 && now.day >= 20) || (now.month == 1 && now.day <= 3);
    let summer = is_summer(now, countries);
    let extra = [
        "CHILL",
        "FEEL_GOOD",
        "RELAX",
        "ENERGY",
        "WELLBEING",
        "FOCUS",
        "HOME",
        "ALONE_TIME",
    ];
    let at = turn % extra.len();
    let exact = mood(activity).map(|mood| mood.id);
    let candidates = exact
        .into_iter()
        .chain(asked.iter().copied())
        .chain((weekend && hour >= 12).then_some("WEEKEND"))
        .chain((summer && (9..=19).contains(&hour)).then_some("SUMMERTIME"))
        .chain(holiday.then_some("HOLIDAY"))
        .chain(suited[start..].iter().chain(&suited[..start]).copied())
        .chain(extra[at..].iter().chain(&extra[..at]).copied());
    let mut chosen: Vec<&str> = Vec::new();
    for id in candidates {
        let out_of_season = match id {
            "SUMMERTIME" => !summer,
            "HOLIDAY" => !holiday,
            "WEEKEND" => !weekend,
            _ => false,
        };
        if !out_of_season && !chosen.contains(&id) {
            chosen.push(id);
        }
        if chosen.len() == 7 {
            break;
        }
    }
    chosen.into_iter().filter_map(mood).collect()
}

/// Where a mood's playlists are listed.
pub fn link(mood: &Mood) -> Link {
    Link {
        browse_id: "FEmusic_moods_and_genres_category".into(),
        params: Some(mood.params.into()),
    }
}

/// The playlists from the shelf whose title suits the mood best; among equals, the one
/// with most of `regional`'s words.
pub fn playlists<'a>(shelves: &'a [Shelf], mood: &Mood, regional: &[&str]) -> Vec<&'a Item> {
    let count = |shelf: &Shelf, words: &[&str]| {
        let title = shelf.title.to_lowercase();
        words.iter().filter(|word| title.contains(*word)).count()
    };
    let is_list = |item: &&Item| {
        let id = item.id.as_str();
        id.starts_with("VL")
            || (item.kind == Kind::Playlist
                && ["RD", "PL", "OLAK"].iter().any(|p| id.starts_with(p)))
    };
    let shelves: Vec<(usize, usize, Vec<&Item>)> = shelves
        .iter()
        .map(|shelf| {
            let items = shelf.items.iter().filter(is_list).collect();
            (count(shelf, mood.words), count(shelf, regional), items)
        })
        .filter(|(_, _, items): &(usize, usize, Vec<&Item>)| !items.is_empty())
        .collect();
    let best = shelves.iter().map(|(fit, _, _)| *fit).max();
    shelves
        .into_iter()
        .filter(|(fit, _, _)| Some(*fit) == best)
        .min_by_key(|(_, regional, _)| std::cmp::Reverse(*regional))
        .map(|(_, _, items)| items)
        .unwrap_or_default()
}

/// Up to 60 songs, shuffled, from three of the playlists that suit the mood in each feed
/// country (or the one YouTube picks), as today.
pub fn mix(youtube: &YouTube, mood: &Mood) -> Result<Vec<Track>> {
    let countries = youtube.countries(&crate::choices::feed_countries());
    let found: Vec<Vec<Track>> = std::thread::scope(|scope| {
        let asks: Vec<_> = countries
            .iter()
            .map(|country| scope.spawn(move || in_country(youtube, mood, country)))
            .collect();
        asks.into_iter().filter_map(|ask| ask.join().ok()).collect()
    });
    let mut seen = HashSet::new();
    let mut tracks: Vec<Track> = found
        .into_iter()
        .flatten()
        .filter(|track| !track.video_id.is_empty() && seen.insert(track.video_id.clone()))
        .collect();
    ensure!(!tracks.is_empty(), "Couldn’t load {}", mood.title);
    fastrand::shuffle(&mut tracks);
    tracks.truncate(60);
    Ok(tracks)
}

/// One country's songs for the mood, from three of its six best playlists.
fn in_country(youtube: &YouTube, mood: &Mood, country: &str) -> Vec<Track> {
    let youtube = youtube.in_country(country);
    let Ok(page) = youtube.browse(&link(mood)) else {
        return Vec::new();
    };
    let mut page = page.data;
    if !page.grid.is_empty() {
        page.shelves.push(Shelf {
            title: page.title.clone(),
            strapline: None,
            layout: Layout::Square,
            items: page.grid,
            see_all: None,
        });
    }
    let mut chosen: Vec<&Item> = playlists(&page.shelves, mood, regional_words(country));
    chosen.truncate(6);
    fastrand::shuffle(&mut chosen);
    chosen
        .iter()
        .take(3)
        .filter_map(|item| youtube.playlist(item.id.trim_start_matches("VL")).ok())
        .flat_map(|part| part.data.tracks)
        .collect()
}

/// Each mood's line on its Picked for you card, from today's liveMoods.ts.
const LINES: &[(&str, &str)] = &[
    ("ENERGY", "Loud, fast songs that keep you going."),
    ("RELAX", "Soft, easy music to help you unwind."),
    ("FEELING_BLUE", "Songs for when it’s that kind of day."),
    ("FEEL_GOOD", "Sunny, upbeat tracks to brighten things."),
    ("FOCUS", "Even, steady music for deep work."),
    ("HEARTBREAK", "Songs for getting over someone."),
    ("LOVE", "Songs for when you’re smitten."),
    ("AFTER_HOURS", "Smooth late-night music for quiet streets."),
    ("ALONE_TIME", "Gentle songs for some time alone."),
    ("CHILL", "Relaxed music for taking it slow."),
    ("COMMUTING", "Something good for the journey."),
    ("EATING_COOKING", "Cosy music for the stove and the table."),
    ("EVENING", "Soft songs to ease out of the day."),
    ("FITNESS", "Heavy-hitters for one more rep."),
    ("GAMING", "Music to play games to."),
    ("HOME", "Easy music for staying in."),
    ("MORNING", "Cheerful songs to get the day going."),
    ("MOTIVATION", "Big songs to get you moving."),
    ("OUTDOORS", "Songs for open skies and long walks."),
    ("PARTY", "Songs that keep the dance floor full."),
    ("SLEEP", "Quiet, soothing sounds for falling asleep."),
    ("SOCIAL", "Songs the whole room can sing."),
    ("SPORTS", "Big-match energy from kickoff to whistle."),
    ("SUMMERTIME", "Warm-weather songs for long days."),
    ("HOLIDAY", "Seasonal favourites for the holidays."),
    ("WEEKEND", "Easygoing music for days off."),
    ("WELLBEING", "Calm sounds for yoga and mindfulness."),
    ("WORK", "Unobtrusive instrumentals to get through the list."),
];

impl Mood {
    pub fn line(&self) -> &'static str {
        LINES
            .iter()
            .find(|(id, _)| *id == self.id)
            .map_or("", |(_, line)| line)
    }
}
