//! The user's settings that affect how Ciel behaves deep inside. They are set at startup
//! and whenever Settings changes them.

use std::sync::{
    RwLock,
    atomic::{AtomicBool, Ordering::Relaxed},
};

use serde_json::Value;

use crate::{ai_music, store::JsonFile};

// shortcut: these are global switches, since one Ciel has one listener. Pass them as
// arguments if one Ciel ever plays for two accounts.
/// Content Preference › Hide AI music.
pub static HIDE_AI_MUSIC: AtomicBool = AtomicBool::new(false);
/// Content Preference › Mark AI music.
pub static MARK_AI_MUSIC: AtomicBool = AtomicBool::new(true);
/// Content Preference › Prefer Music Only.
pub static PREFER_MUSIC_ONLY: AtomicBool = AtomicBool::new(false);
/// Account & Integrations › Share Listening Activity to YouTube.
pub static SHARE_HISTORY: AtomicBool = AtomicBool::new(true);
/// Account & Integrations › YouTube Premium Audio.
pub static PREMIUM_AUDIO: AtomicBool = AtomicBool::new(false);
/// Playback › Sync Song.
pub static SYNC_SONG: AtomicBool = AtomicBool::new(true);
/// In Listen Together everyone must hear the same version, so Prefer Music Only is
/// paused.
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

/// Where Feed countries is kept.
pub const COUNTRIES_KEY: &str = "feedCountries";

/// Every country YouTube knows, by code and name, as version 2 lists them.
pub fn countries() -> impl Iterator<Item = (&'static str, &'static str)> {
    include_str!("countries.txt")
        .lines()
        .filter_map(|line| line.split_once(' '))
}

/// Each switch under its name in version 2's settings.
pub static NAMED: [(&str, &AtomicBool); 6] = [
    ("hideAiMusic", &HIDE_AI_MUSIC),
    ("markAiMusic", &MARK_AI_MUSIC),
    ("preferMusicOnly", &PREFER_MUSIC_ONLY),
    ("shareHistory", &SHARE_HISTORY),
    ("premiumAudio", &PREMIUM_AUDIO),
    ("syncSong", &SYNC_SONG),
];

/// Puts what the settings file says into effect.
pub fn load(settings: &JsonFile) {
    for (name, choice) in NAMED {
        if let Some(on) = settings.get(name).and_then(Value::as_bool) {
            set(choice, on);
        }
    }
    let saved = settings.get(COUNTRIES_KEY).cloned().unwrap_or_default();
    let mut chosen: Vec<String> = serde_json::from_value(saved).unwrap_or_default();
    chosen.retain(|code| countries().any(|(known, _)| known == code));
    set_feed_countries(chosen);
    ai_music::load(settings.get(ai_music::KEY));
}

/// A switch that was just changed, if it is one that reaches into Ciel.
pub fn changed(name: &str, on: bool) {
    if let Some((_, choice)) = NAMED.iter().find(|(n, _)| *n == name) {
        set(choice, on);
    }
}

pub fn on(choice: &AtomicBool) -> bool {
    choice.load(Relaxed)
}

pub fn set(choice: &AtomicBool, on: bool) {
    choice.store(on, Relaxed);
}
