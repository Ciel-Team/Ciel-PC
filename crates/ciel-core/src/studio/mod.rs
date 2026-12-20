//! Studio: a playlist from a description, as the phone's `data/intelligence` makes it.
//! The words are read by rules into a brief (genres, moods, artists, length, how it
//! should rise and fall); searches are planned from the brief, run on YouTube Music,
//! and the songs they find ranked, spread out and put in order. Where Ciel has the text
//! model, a search whose meaning is closer to the description counts for more.

mod lexicon;
mod parse;
mod plan;
mod rank;
mod run;

pub use lexicon::energy_of;
pub use parse::parse;
pub use plan::plan;
pub use rank::{Draft, Query, QueryKind, Taste, artist_key_of};
pub use run::{Progress, Scorer, generate};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    Steady,
    Build,
    Peak,
    WindDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vocals {
    Any,
    Vocal,
    Instrumental,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Brief {
    pub prompt: String,
    pub title: String,
    pub count: usize,
    pub minutes: Option<u32>,
    pub moods: Vec<String>,
    pub genres: Vec<String>,
    pub avoid: Vec<String>,
    pub seed_artists: Vec<String>,
    pub avoid_artists: Vec<String>,
    pub era: Option<String>,
    pub energy: Curve,
    /// 0 for songs you know, 1 for new ones.
    pub discovery: f32,
    /// 0 for hits, 1 for deep cuts.
    pub underground: f32,
    pub clean: bool,
    pub vocals: Vocals,
    pub allow_variants: bool,
    pub max_per_artist: usize,
    /// What the reading noticed, for the person to see.
    pub notes: Vec<String>,
}

pub const DEFAULT_COUNT: usize = 30;
pub const MIN_COUNT: usize = 5;
pub const MAX_COUNT: usize = 200;
const MIN_MINUTES: u32 = 15;
const MAX_MINUTES: u32 = 12 * 60;
const MAX_PER_ARTIST: usize = 10;
const MAX_TITLE: usize = 80;
pub const AVERAGE_SONG_MINUTES: f64 = 3.6;

impl Brief {
    /// The brief made consistent: what is both wanted and avoided left out, numbers in range.
    pub fn validated(mut self) -> Self {
        let same = |a: &String, b: &String| a.eq_ignore_ascii_case(b);
        let clash: Vec<String> = self
            .genres
            .iter()
            .filter(|g| self.avoid.iter().any(|a| same(a, g)))
            .cloned()
            .collect();
        if !clash.is_empty() {
            self.notes.push(format!(
                "Asked both for and against {}; leaving them out.",
                clash.join(", ")
            ));
        }
        let artists: Vec<String> = self
            .seed_artists
            .iter()
            .filter(|s| self.avoid_artists.iter().any(|a| same(a, s)))
            .cloned()
            .collect();
        if !artists.is_empty() {
            self.notes.push(format!(
                "{} was both a reference and excluded; excluding.",
                artists.join(", ")
            ));
        }
        let count = self.minutes.map_or(self.count, |m| {
            (f64::from(m) / AVERAGE_SONG_MINUTES) as usize
        });
        self.title = self.title.trim().chars().take(MAX_TITLE).collect();
        if self.title.is_empty() {
            "New mix".clone_into(&mut self.title);
        }
        self.count = count.clamp(MIN_COUNT, MAX_COUNT);
        self.minutes = self.minutes.map(|m| m.clamp(MIN_MINUTES, MAX_MINUTES));
        self.moods = cleaned(&self.moods);
        self.genres = cleaned(&self.genres)
            .into_iter()
            .filter(|g| !clash.iter().any(|c| same(c, g)))
            .collect();
        self.avoid = cleaned(&self.avoid);
        self.seed_artists = cleaned(&self.seed_artists)
            .into_iter()
            .filter(|s| !artists.iter().any(|a| same(a, s)))
            .collect();
        self.avoid_artists = cleaned(&self.avoid_artists);
        self.discovery = self.discovery.clamp(0.0, 1.0);
        self.underground = self.underground.clamp(0.0, 1.0);
        self.max_per_artist = self.max_per_artist.clamp(1, MAX_PER_ARTIST);
        let mut seen = std::collections::HashSet::new();
        self.notes.retain(|note| seen.insert(note.clone()));
        self
    }
}

fn cleaned(words: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    words
        .iter()
        .map(|w| w.trim().to_owned())
        .filter(|w| !w.is_empty() && seen.insert(w.to_lowercase()))
        .collect()
}

#[cfg(test)]
mod tests;
