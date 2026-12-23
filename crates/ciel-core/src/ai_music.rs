//! AI music: detected from the name, reported by the user (which also hides the artist),
//! labelled by YouTube, or heard (`ciel_audio::fakeprint`).

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    sync::{LazyLock, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard},
};

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    choices::{HIDE_AI_MUSIC, MARK_AI_MUSIC, on},
    model::Named,
};

/// Where the reports and labels are kept in the settings file.
pub const KEY: &str = "aiMusic";

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Known {
    /// Each reported song, with its artists' keys.
    reports: BTreeMap<String, Vec<String>>,
    /// Songs YouTube says were made with AI.
    labeled: BTreeSet<String>,
    /// Songs that have been listened to, and whether each sounded made by AI.
    heard: BTreeMap<String, bool>,
}

/// shortcut: past this many verdicts one is forgotten at random, and that song is simply
/// listened to again.
const MOST_HEARD: usize = 5000;

static KNOWN: LazyLock<RwLock<Known>> = LazyLock::new(RwLock::default);

static NAME_SIGNS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:ai[- ]?(?:generated|cover|covers|song|songs|music|version|remix|vocals?)|made with ai|suno(?:\s?ai)?|udio)\b")
        .expect("the pattern is valid")
});
static NAME_SPLIT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\s*(?:•|·|,|&|\bfeat\.?|\bft\.?)\s*").expect("the pattern is valid")
});

fn known() -> RwLockReadGuard<'static, Known> {
    KNOWN.read().unwrap_or_else(PoisonError::into_inner)
}

fn change() -> RwLockWriteGuard<'static, Known> {
    KNOWN.write().unwrap_or_else(PoisonError::into_inner)
}

/// Loads what the settings file held.
pub fn load(saved: Option<&Value>) {
    let saved = saved.and_then(|saved| serde_json::from_value(saved.clone()).ok());
    *change() = saved.unwrap_or_default();
}

fn named(name: &str) -> String {
    format!("name:{}", name.trim().to_lowercase())
}

/// An artist is identified by both channel and name.
fn keys(artists: &[Named]) -> BTreeSet<String> {
    let keys = artists.iter().flat_map(|artist| {
        let name = Some(artist.name.as_str()).filter(|name| !name.trim().is_empty());
        artist.id.clone().into_iter().chain(name.map(named))
    });
    keys.collect()
}

pub fn reported(id: &str) -> bool {
    known().reports.contains_key(id)
}

/// Reports a song, or removes the report. Returns what to save under [`KEY`].
pub fn toggle_report(id: &str, artists: &[Named]) -> Value {
    let mut known = change();
    if known.reports.remove(id).is_none() {
        let keys = keys(artists).into_iter().collect();
        known.reports.insert(id.to_owned(), keys);
    }
    json!(*known)
}

/// Remembers YouTube's label. Returns what to save under [`KEY`], if it is new.
pub fn mark_labeled(id: &str) -> Option<Value> {
    let mut known = change();
    known.labeled.insert(id.to_owned()).then(|| json!(*known))
}

pub fn name_says_ai(texts: &[&str]) -> bool {
    texts.iter().any(|text| NAME_SIGNS.is_match(text))
}

/// What listening to the song said, if it was listened to.
pub fn heard(id: &str) -> Option<bool> {
    known().heard.get(id).copied()
}

/// Remembers what listening to a song said. Returns what to save under [`KEY`].
pub fn mark_heard(id: &str, ai: bool) -> Value {
    let mut known = change();
    if known.heard.len() >= MOST_HEARD {
        known.heard.pop_first();
    }
    known.heard.insert(id.to_owned(), ai);
    json!(*known)
}

impl Known {
    fn says_ai(&self, id: &str, texts: &[&str]) -> bool {
        self.labeled.contains(id) || self.heard.get(id) == Some(&true) || name_says_ai(texts)
    }
}

/// Whether a song gets the AI mark.
pub fn marked(id: &str, title: &str, names: &str) -> bool {
    let known = known();
    on(&MARK_AI_MUSIC) && (known.reports.contains_key(id) || known.says_ai(id, &[title, names]))
}

/// Whether to hide a song or a card. `names` is its artist line; `artist` means the card
/// is an artist.
pub fn hidden(
    id: &str,
    title: &str,
    names: &str,
    artists: &[Named],
    album: &str,
    artist: bool,
) -> bool {
    let known = known();
    if known.reports.contains_key(id) {
        return true;
    }
    if !known.reports.is_empty() {
        let blocked: HashSet<&str> = known
            .reports
            .values()
            .flatten()
            .map(String::as_str)
            .collect();
        let is_blocked = |key: String| blocked.contains(key.as_str());
        if keys(artists).into_iter().any(is_blocked)
            || NAME_SPLIT.split(names).map(named).any(is_blocked)
            || (artist && (is_blocked(id.to_owned()) || is_blocked(named(title))))
        {
            return true;
        }
    }
    on(&HIDE_AI_MUSIC) && known.says_ai(id, &[title, names, album])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_music_is_known_by_its_name() {
        assert!(name_says_ai(&["Bohemian Rhapsody (AI Cover)"]));
        assert!(name_says_ai(&["Suno AI"]));
        assert!(name_says_ai(&["x", "made with AI"]));
        assert!(!name_says_ai(&["Aint No Sunshine", "Bill Withers", "Air"]));
        assert!(!name_says_ai(&["Studio"]));
    }

    #[test]
    fn a_song_that_sounds_ai_is_marked_and_stays_so() {
        // Its own list: the other tests reload the shared one while this runs.
        let mut known = Known::default();
        known.heard.insert("heard111111".into(), true);
        known.heard.insert("heard222222".into(), false);
        assert!(known.says_ai("heard111111", &["Song"]));
        assert!(!known.says_ai("heard222222", &["Song"]));
        let saved: Known = serde_json::from_value(json!(known)).unwrap();
        assert_eq!(saved.heard.get("heard111111"), Some(&true));
    }

    #[test]
    fn a_report_hides_the_artist_until_taken_back() {
        let artists = [Named {
            name: "Nobody Real".into(),
            id: Some("UCfake".into()),
        }];
        let other = |id: &str, names: &str| hidden(id, "Other", names, &[], "", false);
        let kept = toggle_report("reported111", &artists);
        assert!(other("reported111", ""));
        assert!(other("different11", "Someone, Nobody Real"));
        assert!(hidden("UCfake", "Nobody Real", "", &[], "", true));
        assert!(!other("different11", "Somebody Else"));
        load(Some(&kept));
        assert!(reported("reported111"), "it comes back from the settings");
        toggle_report("reported111", &artists);
        assert!(!other("different11", "Nobody Real"));
    }
}
