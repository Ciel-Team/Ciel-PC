//! The listener's choices that reach deep into Ciel, as Ciel Desktop names them: set
//! from Settings when Ciel starts and when they change.

use std::sync::{
    LazyLock, RwLock,
    atomic::{AtomicBool, Ordering::Relaxed},
};

use regex::Regex;

// shortcut: process-wide switches, since there is one listener per Ciel; pass them
// along explicitly if one Ciel ever plays for two accounts.
/// Content Preference › Hide AI music.
pub static HIDE_AI_MUSIC: AtomicBool = AtomicBool::new(false);
/// Content Preference › Prefer Music Only.
pub static PREFER_MUSIC_ONLY: AtomicBool = AtomicBool::new(false);
/// Account & Integrations › Share Listening Activity to YouTube.
pub static SHARE_HISTORY: AtomicBool = AtomicBool::new(true);
/// Account & Integrations › YouTube Premium Audio.
pub static PREMIUM_AUDIO: AtomicBool = AtomicBool::new(false);
/// Playback › Sync Song.
pub static SYNC_SONG: AtomicBool = AtomicBool::new(true);
/// In Listen Together, where everyone hears the same cut, so Prefer Music Only waits.
pub static IN_PARTY: AtomicBool = AtomicBool::new(false);

/// Content Preference › Feed countries: Home and Explore as these countries see them;
/// none means the one YouTube sees this computer in.
static FEED_COUNTRIES: RwLock<Vec<String>> = RwLock::new(Vec::new());

pub fn feed_countries() -> Vec<String> {
    FEED_COUNTRIES.read().map(|c| c.clone()).unwrap_or_default()
}

pub fn set_feed_countries(countries: Vec<String>) {
    if let Ok(mut kept) = FEED_COUNTRIES.write() {
        *kept = countries;
    }
}

pub fn on(choice: &AtomicBool) -> bool {
    choice.load(Relaxed)
}

pub fn set(choice: &AtomicBool, on: bool) {
    choice.store(on, Relaxed);
}

static NAME_SIGNS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:ai[- ]?(?:generated|cover|covers|song|songs|music|version|remix|vocals?)|made with ai|suno(?:\s?ai)?|udio)\b")
        .expect("the pattern is valid")
});

/// Named as made by AI, as `nameSaysAi` in Ciel Desktop reads it.
pub fn name_says_ai(texts: &[&str]) -> bool {
    texts.iter().any(|text| NAME_SIGNS.is_match(text))
}

/// Hidden by Hide AI music.
pub fn ai_hidden(title: &str, artists: &str, album: &str) -> bool {
    on(&HIDE_AI_MUSIC) && name_says_ai(&[title, artists, album])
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
}
